using System;
using BeatSaberMarkupLanguage.Attributes;
using BeatSaberMarkupLanguage.GameplaySetup;
using BeatSaberMarkupLanguage.MenuButtons;
using HarmonyLib;
using HMUI;
using ScriptSaber.Game;
using ScriptSaber.Host;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.XR;
using VRUIControls;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

namespace ScriptSaber.Viewer
{
    internal sealed class ViewerMenu : IDisposable
    {
        private const string Title = "ScriptSaber";
        private static ViewerMenu? active;

        internal static Func<VRController, Vector2> ReadStick { get; set; } = ReadXrStick;

        private readonly NativeMethods native;
        private readonly SourceFiles files;
        private readonly SaberShaders shaders;
        private readonly Logger logger;
        private readonly MenuButton openButton;
        private MenuButtons? buttons;
        private GameplaySetup? setup;
        [UIObject("viewer-mount")]
        private GameObject? mount = null;
        private ViewerPanel? soloTab;
        private ViewerFlow? flow;

        internal ViewerMenu(NativeMethods native, SourceFiles files, SaberShaders shaders, Logger logger)
        {
            this.native = native;
            this.files = files;
            this.shaders = shaders;
            this.logger = logger;
            openButton = new MenuButton(Title, OpenFull);
        }

        internal void Start()
        {
            active = this;
            MenuRegistration.Start(Register);
        }

        internal void Patch(Harmony harmony)
        {
            harmony.Patch(GameMembers.ProcessPointer,
                postfix: new HarmonyMethod(typeof(ViewerMenu), nameof(ForwardHover)));
        }

        private void Register()
        {
            Try(() =>
            {
                var current = MenuRegistration.Buttons();
                if (buttons == current) return;
                current.RegisterButton(openButton);
                buttons = current;
            });
            Try(() =>
            {
                var current = MenuRegistration.Setup();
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
            if (flow == null) flow = CreateFlow(main);
            GameMembers.PresentFlow.Invoke(main,
                new object?[] { flow, null, ViewController.AnimationDirection.Horizontal, false, false });
        });

        private ViewerFlow CreateFlow(MainFlowCoordinator main)
        {
            int layer = main.gameObject.layer;
            var root = new GameObject("ScriptSaber menu flow");
            GameObject? center = null, left = null, right = null;
            try
            {
                root.layer = layer;
                var session = root.AddComponent<ViewerSession>();
                session.Initialize(native, files, shaders, logger, HostKind.Vr);
                var candidate = root.AddComponent<ViewerFlow>();
                var mainPane = CreateView(session, Pane.Main, layer, 118f, out center);
                var leftPane = CreateView(session, Pane.Left, layer, 64f, out left);
                var rightPane = CreateView(session, Pane.Right, layer, 85f, out right);
                session.Attach(mainPane.Panel, leftPane.Panel, rightPane.Panel);
                candidate.Initialize(main, session, mainPane.View, leftPane.View, rightPane.View);
                return candidate;
            }
            catch
            {
                Object.Destroy(right);
                Object.Destroy(left);
                Object.Destroy(center);
                Object.Destroy(root);
                throw;
            }
        }

        [UIAction("#post-parse")]
        private void AttachSoloTab()
        {
            if (mount == null) return;
            if (soloTab != null && soloTab.transform.parent == mount.transform) return;
            RemoveCompact();
            var body = new GameObject("ScriptSaber Solo tab panel", typeof(RectTransform));
            try
            {
                body.SetActive(false);
                body.transform.SetParent(mount.transform, false);
                body.layer = mount.layer;
                var group = mount.GetComponentsInParent<GameplaySetupViewController>(true)[0].canvasGroup;
                var session = body.AddComponent<ViewerSession>();
                session.Initialize(native, files, shaders, logger, HostKind.VrSolo);
                var panel = body.AddComponent<ViewerPanel>();
                panel.Initialize(session, shaders, (RectTransform)body.transform, group, Pane.Main, isSoloTab: true);
                session.Attach(panel);
                body.AddComponent<ViewerRaycaster>().Panel = panel;
                body.SetActive(true);
                soloTab = panel;
            }
            catch
            {
                Object.Destroy(body);
                throw;
            }
        }

        private void RemoveCompact()
        {
            if (soloTab == null) return;
            soloTab.GetComponent<ViewerSession>().Close();
            soloTab.gameObject.SetActive(false);
            Object.Destroy(soloTab.gameObject);
            soloTab = null;
        }

        private (ViewerView View, ViewerPanel Panel) CreateView(ViewerSession session, Pane pane, int layer, float width,
            out GameObject screen)
        {
            screen = new GameObject($"ScriptSaber {pane} viewer", typeof(RectTransform), typeof(Canvas), typeof(CanvasGroup));
            screen.layer = layer;
            screen.SetActive(false);
            screen.GetComponent<Canvas>().renderMode = RenderMode.WorldSpace;
            ((RectTransform)screen.transform).sizeDelta = new Vector2(width, 73.75f);
            var raycaster = screen.AddComponent<ViewerRaycaster>();
            var view = screen.AddComponent<ViewerView>();
            var body = new GameObject($"ScriptSaber {pane} panel", typeof(RectTransform));
            body.transform.SetParent(screen.transform, false);
            body.layer = layer;
            var bounds = (RectTransform)body.transform;
            var panel = body.AddComponent<ViewerPanel>();
            panel.Initialize(session, shaders, bounds, screen.GetComponent<CanvasGroup>(), pane, isSoloTab: false);
            raycaster.Panel = panel;
            return (view, panel);
        }

        private static void ForwardHover(VRPointer __instance, PointerEventData __0)
        {
            GameObject target = __0.pointerCurrentRaycast.gameObject;
            if (target != null && target.TryGetComponent(out ViewerPanel panel))
            {
                var controller = PointerController.Active(__instance);
                if (controller != null && controller.active && panel.CanReceivePointer)
                    active?.Try(() => panel.Hover(__0, panel.ReadsStick ? ReadStick(controller) : (Vector2?)null));
            }
        }

        private static Vector2 ReadXrStick(VRController _)
        {
            // The game's deviceless thumbstick also reports the mouse wheel on its X axis.
            InputDevice device = InputDevices.GetDeviceAtXRNode(XRNode.RightHand);
            return device.TryGetFeatureValue(CommonUsages.primary2DAxis, out Vector2 axis) ? axis : Vector2.zero;
        }

        private void Try(Action action)
        {
            try { action(); }
            catch (Exception error) { logger.Error(error); }
        }

        public void Dispose()
        {
            active = null;
            MenuRegistration.Stop(Register);
            Try(() => buttons?.UnregisterButton(openButton));
            Try(RemoveCompact);
            Try(() => setup?.RemoveTab(Title));
            if (flow != null)
            {
                flow.Close();
                Object.Destroy(flow.gameObject);
            }
        }
    }

    internal sealed class ViewerView : ViewController
    {
    }

    internal sealed class ViewerFlow : FlowCoordinator
    {
        private MainFlowCoordinator owner = null!;
        private ViewerSession session = null!;
        private ViewerView mainView = null!, leftView = null!, rightView = null!;

        internal void Initialize(MainFlowCoordinator owner, ViewerSession session, ViewerView mainView,
            ViewerView leftView, ViewerView rightView)
        {
            this.owner = owner;
            this.session = session;
            (this.mainView, this.leftView, this.rightView) = (mainView, leftView, rightView);
            GameMembers.InputModule(this) = GameMembers.InputModule(owner);
        }

        protected override void DidActivate(bool firstActivation, bool addedToHierarchy, bool screenSystemEnabling)
        {
            if (firstActivation)
            {
                SetTitle("ScriptSaber");
                showBackButton = true;
            }
            ProvideInitialViewControllers(mainView, leftView, rightView, null, null);
            session.SetPresented(true);
        }

        protected override void DidDeactivate(bool removedFromHierarchy, bool screenSystemDisabling) =>
            session?.SetPresented(false);

        protected override void BackButtonWasPressed(ViewController topViewController) =>
            GameMembers.DismissFlow.Invoke(owner,
                new object?[] { this, ViewController.AnimationDirection.Horizontal, null, false });

        internal void Close()
        {
            session.SetPresented(false);
            if (mainView != null) Object.Destroy(mainView.gameObject);
            if (leftView != null) Object.Destroy(leftView.gameObject);
            if (rightView != null) Object.Destroy(rightView.gameObject);
        }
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
