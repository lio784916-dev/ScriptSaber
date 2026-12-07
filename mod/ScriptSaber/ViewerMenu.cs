using System;
using System.Reflection;
using BeatSaberMarkupLanguage.Attributes;
using BeatSaberMarkupLanguage.GameplaySetup;
using BeatSaberMarkupLanguage.MenuButtons;
using BeatSaberMarkupLanguage.Util;
using HarmonyLib;
using HMUI;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.XR;
using VRUIControls;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

namespace ScriptSaber
{
    internal sealed class ViewerMenu : IDisposable
    {
        private const string Title = "ScriptSaber";
        private static ViewerMenu? active;

        internal static Func<VRController, float> ReadHorizontalStick { get; set; } = ReadXrHorizontalStick;

        private readonly NativeMethods native;
        private readonly ViewerFiles files;
        private readonly SaberShaders shaders;
        private readonly Logger logger;
        private readonly MenuButton openButton;
        private MenuButtons? buttons;
        private GameplaySetup? setup;
        [UIObject("viewer-mount")]
        private GameObject? mount = null;
        private ViewerPanel? soloTab;
        private ViewerFlow? flow;
        private ViewerPanel? full;

        internal ViewerMenu(NativeMethods native, ViewerFiles files, SaberShaders shaders, Logger logger)
        {
            this.native = native;
            this.files = files;
            this.shaders = shaders;
            this.logger = logger;
            openButton = new MenuButton(Title, OpenFull);
        }

        internal void Patch(Harmony harmony)
        {
            active = this;
            MainMenuAwaiter.MainMenuInitializing += Register;
            harmony.Patch(AccessTools.DeclaredMethod(typeof(VRPointer), nameof(VRPointer.Process)),
                postfix: new HarmonyMethod(typeof(ViewerMenu), nameof(ForwardHover)));
        }

        private void Register()
        {
            Try(() =>
            {
                var current = MenuButtons.Instance;
                if (buttons == current) return;
                current.RegisterButton(openButton);
                buttons = current;
            });
            Try(() =>
            {
                var current = GameplaySetup.Instance;
                if (setup == current) return;
                current.AddTab(Title, "ScriptSaber.ViewerTab.bsml", this, MenuType.Solo);
                setup = current;
            });
        }

        private void OpenFull() => Try(() =>
        {
            MainFlowCoordinator main = Object.FindObjectOfType<MainFlowCoordinator>();
            if (main == null || (flow != null && flow.isActivated))
                return;
            if (flow == null)
            {
                flow = new GameObject("ScriptSaber menu flow").AddComponent<ViewerFlow>();
                var screen = new GameObject("ScriptSaber full viewer", typeof(RectTransform), typeof(Canvas), typeof(CanvasGroup))
                { layer = main.gameObject.layer };
                screen.SetActive(false);
                var canvas = screen.GetComponent<Canvas>();
                canvas.renderMode = RenderMode.WorldSpace;
                var rect = (RectTransform)screen.transform;
                rect.sizeDelta = new Vector2(118f, 73.75f);
                var raycaster = screen.AddComponent<ViewerRaycaster>();
                var view = screen.AddComponent<ViewerView>();
                var body = new GameObject("ScriptSaber full panel", typeof(RectTransform)) { layer = screen.layer };
                body.transform.SetParent(screen.transform, false);
                var bounds = (RectTransform)body.transform;
                bounds.anchorMin = Vector2.zero;
                bounds.anchorMax = Vector2.one;
                bounds.offsetMin = Vector2.zero;
                bounds.offsetMax = Vector2.zero;
                full = CreatePanel(body, bounds, screen.GetComponent<CanvasGroup>(), false);
                raycaster.Panel = full;
                flow.Initialize(main, view, full);
                screen.SetActive(true);
            }
            main.PresentFlowCoordinator(flow, null, ViewController.AnimationDirection.Horizontal, false, false);
        });

        [UIAction("#post-parse")]
        private void AttachSoloTab()
        {
            if (mount == null) return;
            if (soloTab != null && soloTab.transform.parent == mount.transform) return;
            RemoveCompact();
            var body = new GameObject("ScriptSaber Solo tab panel", typeof(RectTransform)) { layer = mount.layer };
            body.SetActive(false);
            body.transform.SetParent(mount.transform, false);
            var group = mount.GetComponentInParent<GameplaySetupViewController>(true).canvasGroup;
            soloTab = CreatePanel(body, (RectTransform)body.transform, group, true);
            body.AddComponent<ViewerRaycaster>().Panel = soloTab;
            body.SetActive(true);
        }

        private void RemoveCompact()
        {
            if (soloTab == null) return;
            soloTab.Close();
            Object.Destroy(soloTab.gameObject);
            soloTab = null;
        }

        private ViewerPanel CreatePanel(GameObject root, RectTransform rect, CanvasGroup? menuGroup, bool compactMode)
        {
            var panel = root.AddComponent<ViewerPanel>();
            var session = new RuntimeSession(native);
            try
            {
                panel.Initialize(session, files, shaders, logger, rect, menuGroup, compactMode);
                return panel;
            }
            catch
            {
                session.Dispose();
                throw;
            }
        }

        private static void ForwardHover(VRPointer __instance, PointerEventData __0)
        {
            GameObject target = __0.pointerCurrentRaycast.gameObject;
            if (target != null && target.TryGetComponent(out ViewerPanel panel))
            {
                VRController controller = __instance.lastSelectedVrController;
                if (controller != null && controller.active && panel.CanReceivePointer)
                    active?.Try(() => panel.Hover(__0, ReadHorizontalStick(controller)));
            }
        }

        private static float ReadXrHorizontalStick(VRController controller)
        {
            // The game's deviceless thumbstick also reports the mouse wheel on its X axis.
            InputDevice device = InputDevices.GetDeviceAtXRNode(controller.node);
            return device.TryGetFeatureValue(CommonUsages.primary2DAxis, out Vector2 axis) ? axis.x : 0f;
        }

        private void Try(Action action)
        {
            try { action(); }
            catch (Exception error) { logger.Error(error); }
        }

        public void Dispose()
        {
            active = null;
            MainMenuAwaiter.MainMenuInitializing -= Register;
            Try(() => buttons?.UnregisterButton(openButton));
            Try(RemoveCompact);
            Try(() => setup?.RemoveTab(Title));
            if (full != null)
            {
                full.Close();
                Object.Destroy(full.transform.parent.gameObject);
            }
            if (flow != null) Object.Destroy(flow.gameObject);
        }
    }

    internal sealed class ViewerView : ViewController
    {
    }

    internal sealed class ViewerFlow : FlowCoordinator
    {
        private MainFlowCoordinator owner = null!;
        private ViewerView view = null!;
        private ViewerPanel panel = null!;

        internal void Initialize(MainFlowCoordinator owner, ViewerView view, ViewerPanel panel)
        {
            (this.owner, this.view, this.panel) = (owner, view, panel);
            FieldInfo input = AccessTools.Field(typeof(FlowCoordinator), "_baseInputModule");
            input.SetValue(this, input.GetValue(owner));
        }

        protected override void DidActivate(bool firstActivation, bool addedToHierarchy, bool screenSystemEnabling)
        {
            if (firstActivation)
            {
                SetTitle("ScriptSaber");
                showBackButton = true;
            }
            ProvideInitialViewControllers(view, null, null, null, null);
            panel.Refresh();
        }

        protected override void BackButtonWasPressed(ViewController topViewController) =>
            owner.DismissFlowCoordinator(this, ViewController.AnimationDirection.Horizontal, null, false);
    }

    internal sealed class ViewerRaycaster : BaseRaycaster
    {
        internal ViewerPanel Panel = null!;
        public override Camera eventCamera => null!;
        // Like a canvas overlay, this panel wins over background graphics underneath it.
        // A hit is only offered within the visible panel rectangle.
        public override int sortOrderPriority => 1;

        public override void Raycast(PointerEventData data, System.Collections.Generic.List<RaycastResult> results)
        {
            if (Panel == null || !Panel.CanReceivePointer)
                return;

            RectTransform rect = Panel.Bounds;
            RaycastResult incoming = data.pointerCurrentRaycast;
            var ray = new Ray(incoming.worldPosition, incoming.worldNormal);
            if (!Panel.Surface.Intersect(rect, ray, out float distance, out Vector3 normal))
                return;
            Vector3 hit = ray.GetPoint(distance);
            Vector2 normalized = Panel.Point(hit);
            if (normalized.x < 0f || normalized.x >= 1f || normalized.y < 0f || normalized.y >= 1f)
                return;

            results.Add(new RaycastResult
            {
                gameObject = Panel.gameObject,
                module = this,
                distance = distance,
                worldPosition = hit,
                worldNormal = normal,
                screenPosition = new Vector2(hit.x, hit.y),
                index = results.Count,
            });
        }
    }
}
