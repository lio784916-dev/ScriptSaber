use super::dialogs::native_path;
use super::smoke::{NAVIGATION_PROBE_URL, Smoke, Stats, observe_preview_download};
use super::{Event, Queue, wide};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CoTaskMemPWSTR, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DownloadStartingEventHandler,
    LaunchingExternalUriSchemeEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::Win32::Foundation::{E_INVALIDARG, E_OUTOFMEMORY, E_POINTER};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{BOOL, Error, Interface, PCWSTR, PWSTR, Result, w};

pub(super) const ORIGIN: &str = "https://scriptsaber.studio.invalid";
const HOME: &str = "https://scriptsaber.studio.invalid/";
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
     connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const BROWSER_ARGUMENTS: &str = "--disable-background-networking --disable-component-update \
     --host-resolver-rules=\"MAP * ~NOTFOUND\"";

struct Asset {
    route: &'static str,
    content_type: &'static str,
    bytes: &'static [u8],
}
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

pub(super) fn start_environment(queue: &Queue, profile: PCWSTR) -> Result<()> {
    let queue = queue.clone();
    let options = CoreWebView2EnvironmentOptions::default();
    // Configure the options before passing them across the COM boundary.
    unsafe {
        options.set_additional_browser_arguments(BROWSER_ARGUMENTS.to_owned());
        options.set_release_channels(COREWEBVIEW2_RELEASE_CHANNELS_STABLE);
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |status, environment| {
            let result = status.and_then(|()| environment.ok_or_else(|| Error::from(E_POINTER)));
            queue.send(Event::Environment(result))
        },
    ));
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), profile, &options, &handler) }
}

pub(super) fn start_controller(
    queue: &Queue,
    environment: &ICoreWebView2Environment,
) -> Result<()> {
    let window = queue.window;
    let queue = queue.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |status, controller| {
            let result = status.and_then(|()| controller.ok_or_else(|| Error::from(E_POINTER)));
            queue.send(Event::Controller(result))
        },
    ));
    unsafe { environment.CreateCoreWebView2Controller(window, &handler) }
}

pub(super) fn browser_version(environment: &ICoreWebView2Environment) -> Result<String> {
    com_text(|value| unsafe { environment.BrowserVersionString(value) })
}

pub(super) fn prepare(
    queue: &Queue,
    environment: &ICoreWebView2Environment,
    controller: &ICoreWebView2Controller,
    smoke: Option<&Smoke>,
) -> Result<ICoreWebView2> {
    let core = unsafe { controller.CoreWebView2()? };
    configure_settings(&core)?;
    restrict_navigation(
        &core,
        queue,
        smoke.map(|smoke| smoke.stats.clone()),
        smoke.and_then(Smoke::preview_png_path),
    )?;
    intercept_resources(&core, environment, smoke.map(|smoke| smoke.stats.clone()))?;
    register_messages(&core, queue)?;
    Ok(core)
}

fn configure_settings(core: &ICoreWebView2) -> Result<()> {
    unsafe {
        let settings = core.Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsWebMessageEnabled(true)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(false)?;
        let settings = settings.cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(false)?;
        settings.SetIsGeneralAutofillEnabled(false)?;
        // This profile only loads the packaged application. Reputation checks
        // otherwise send the synthetic address to an external service.
        settings
            .cast::<ICoreWebView2Settings8>()?
            .SetIsReputationCheckingRequired(false)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StartupNavigation {
    Pending,
    Loading(u64),
    Complete,
}

fn restrict_navigation(
    core: &ICoreWebView2,
    queue: &Queue,
    stats: Option<Stats>,
    preview_png_path: Option<PathBuf>,
) -> Result<()> {
    let startup = Rc::new(Cell::new(StartupNavigation::Pending));
    let starting = startup.clone();
    let navigation = queue.clone();
    let mut registration = 0;
    unsafe {
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, argument| {
                let argument = argument.ok_or(E_POINTER)?;
                let mut id = 0;
                let allowed = starting.get() == StartupNavigation::Pending
                    && com_text(|value| argument.Uri(value)).is_ok_and(|uri| uri == HOME)
                    && argument.NavigationId(&mut id).is_ok();
                if allowed {
                    starting.set(StartupNavigation::Loading(id));
                } else {
                    argument.SetCancel(true)?;
                    if let Some(stats) = &stats {
                        stats
                            .blocked_navigations
                            .set(stats.blocked_navigations.get() + 1);
                    }
                }
                Ok(())
            })),
            &mut registration,
        )?;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, argument| {
                let argument = argument.ok_or(E_POINTER)?;
                let mut id = 0;
                argument.NavigationId(&mut id)?;
                if startup.get() == StartupNavigation::Loading(id) {
                    let mut success = BOOL(0);
                    argument.IsSuccess(&mut success)?;
                    startup.set(StartupNavigation::Complete);
                    navigation.send(Event::InitialNavigation(success.as_bool()))?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
        core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, argument| {
                if let Some(argument) = argument {
                    argument.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, argument| {
                if let Some(argument) = argument {
                    argument.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
        core.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, argument| {
                    if let Some(argument) = argument {
                        argument.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut registration,
            )?;
        core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, argument| {
                if let Some(argument) = argument {
                    // Exports create their downloads inside this document.
                    let download = argument.DownloadOperation().ok();
                    let local_blob = download
                        .as_ref()
                        .and_then(|download| com_text(|value| download.Uri(value)).ok())
                        .is_some_and(|uri| {
                            uri.strip_prefix("blob:").is_some_and(|url| {
                                url.strip_prefix(HOME).is_some_and(|path| !path.is_empty())
                            })
                        });
                    argument.SetCancel(!local_blob)?;
                    if local_blob
                        && let Some(path) = &preview_png_path
                        && let Some(download) = download
                        && com_text(|value| download.MimeType(value))
                            .is_ok_and(|mime| mime == "image/png")
                    {
                        let filename = wide(path.as_os_str());
                        argument.SetResultFilePath(PCWSTR(filename.as_ptr()))?;
                        argument.SetHandled(true)?;
                        observe_preview_download(&download, path)?;
                    }
                }
                Ok(())
            })),
            &mut registration,
        )?;
    }
    Ok(())
}

fn intercept_resources(
    core: &ICoreWebView2,
    environment: &ICoreWebView2Environment,
    stats: Option<Stats>,
) -> Result<()> {
    let environment = environment.clone();
    let mut registration = 0;
    unsafe {
        core.cast::<ICoreWebView2_22>()?
            .AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, argument| {
                if let Some(argument) = argument {
                    let response =
                        embedded_response(&environment, &argument.Request()?, stats.as_ref())?;
                    argument.SetResponse(&response)?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
    }
    Ok(())
}

fn embedded_response(
    environment: &ICoreWebView2Environment,
    request: &ICoreWebView2WebResourceRequest,
    stats: Option<&Stats>,
) -> Result<ICoreWebView2WebResourceResponse> {
    let url = com_text(|value| unsafe { request.Uri(value) })?;
    let method = com_text(|value| unsafe { request.Method(value) })?;
    let route = url
        .strip_prefix(ORIGIN)
        .filter(|route| route.starts_with('/'));
    if let Some(route) = route
        && method == "GET"
        && let Some(asset) = ASSETS.iter().find(|asset| asset.route == route)
    {
        let headers = wide(format!(
            "Content-Type: {}\r\nContent-Security-Policy: {CSP}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store",
            asset.content_type
        ));
        let stream = unsafe { SHCreateMemStream(Some(asset.bytes)) }.ok_or(E_OUTOFMEMORY)?;
        let response = unsafe {
            environment.CreateWebResourceResponse(&stream, 200, w!("OK"), PCWSTR(headers.as_ptr()))
        }?;
        if let Some(stats) = stats {
            stats.served.set(stats.served.get() + 1);
        }
        return Ok(response);
    }

    let (code, reason) = if route.is_some() {
        if let Some(stats) = stats
            && url.ends_with(".wasm")
        {
            stats.wasm.set(stats.wasm.get() + 1);
        }
        (404, w!("Not Found"))
    } else {
        if let Some(stats) = stats {
            stats.blocked_external.set(stats.blocked_external.get() + 1);
            if url == NAVIGATION_PROBE_URL {
                stats
                    .blocked_probe_requests
                    .set(stats.blocked_probe_requests.get() + 1);
            }
        }
        (403, w!("Forbidden"))
    };
    unsafe { environment.CreateWebResourceResponse(None::<&IStream>, code, reason, PCWSTR::null()) }
}

fn register_messages(core: &ICoreWebView2, queue: &Queue) -> Result<()> {
    let messages = queue.clone();
    let failures = queue.clone();
    let mut registration = 0;
    unsafe {
        core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, argument| {
                if let Some(argument) = argument
                    && com_text(|value| argument.Source(value))? == HOME
                {
                    let text = com_text(|value| argument.WebMessageAsJson(value))?;
                    let dropped = dropped_path(&argument);
                    messages.send(Event::Message { text, dropped })?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
        core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, argument| {
                let argument = argument.ok_or(E_POINTER)?;
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                argument.ProcessFailedKind(&mut kind)?;
                if let Some(message) = fatal_process_failure(kind) {
                    failures.send(Event::Failure(message.into()))?;
                }
                Ok(())
            })),
            &mut registration,
        )?;
    }
    Ok(())
}

fn fatal_process_failure(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Option<&'static str> {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
            Some("The WebView2 browser process exited unexpectedly")
        }
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
            Some("The Studio page renderer exited unexpectedly")
        }
        _ => None,
    }
}

fn dropped_path(argument: &ICoreWebView2WebMessageReceivedEventArgs) -> Result<Option<PathBuf>> {
    unsafe {
        let argument = argument.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?;
        // Ordinary postMessage calls have no collection. The generated
        // non-null wrapper rejects that successful null COM result.
        let mut objects = std::ptr::null_mut();
        (argument.vtable().AdditionalObjects)(argument.as_raw(), &mut objects).ok()?;
        if objects.is_null() {
            return Ok(None);
        }
        let objects = ICoreWebView2ObjectCollectionView::from_raw(objects);
        let mut count = 0;
        objects.Count(&mut count)?;
        match count {
            0 => Ok(None),
            1 => {
                let file = objects.GetValueAtIndex(0)?.cast::<ICoreWebView2File>()?;
                let mut path = PWSTR::null();
                file.Path(&mut path)?;
                let path = native_path(path);
                if !path.is_absolute() {
                    return Err(E_INVALIDARG.into());
                }
                Ok(Some(path))
            }
            _ => Err(E_INVALIDARG.into()),
        }
    }
}

fn com_text(read: impl FnOnce(*mut PWSTR) -> Result<()>) -> Result<String> {
    let mut value = PWSTR::null();
    read(&mut value)?;
    Ok(CoTaskMemPWSTR::from(value).to_string())
}

pub(super) fn navigate(core: &ICoreWebView2) -> Result<()> {
    unsafe { core.Navigate(PCWSTR(wide(HOME).as_ptr())) }
}

pub(super) fn reply(core: &ICoreWebView2, json: &str) -> Result<()> {
    unsafe { core.PostWebMessageAsJson(PCWSTR(wide(json).as_ptr())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_browser_or_main_renderer_exit_is_fatal() {
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        ] {
            assert!(fatal_process_failure(kind).is_some());
        }
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
        ] {
            assert_eq!(fatal_process_failure(kind), None);
        }
    }
}
