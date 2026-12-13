using System;
using System.Linq;
using ScriptSaber.Game;
using ScriptSaber.Interop;
using ScriptSaber.Unity;
using UnityEngine;
using UnityEngine.AddressableAssets;
using UnityEngine.ResourceManagement.AsyncOperations;
using VRUIControls;
using Logger = IPA.Logging.Logger;
using Object = UnityEngine.Object;

namespace ScriptSaber.Sabers
{
    internal sealed class MenuHandheldSabers : IDisposable
    {
        private const string StockModel = "Assets/Prefabs/Sabers/BasicSaberModel.prefab";
        private readonly SaberShaders shaders;
        private readonly Logger logger;
        private readonly SaberTrailOrder trailOrder = new SaberTrailOrder();
        private MenuPlayerController? player;
        private Hand? left, right;
        private uint generation;
        private AsyncOperationHandle<GameObject> stockModel;
        private bool stockLoadFailed;

        internal MenuHandheldSabers(SaberShaders shaders, Logger logger)
        {
            this.shaders = shaders;
            this.logger = logger;
        }

        internal void Update(RuntimeSession runtime, StepInfo step, Color leftColor, Color rightColor, float stockIntensity)
        {
            if (step.PreviewHandheld == 0)
            {
                if (left != null || right != null)
                {
                    ClearHands();
                    runtime.ResetTrails(ContentKind.Preview);
                }
                return;
            }

            if (player == null) player = Object.FindObjectOfType<MenuPlayerController>();
            if (player == null || player.leftController == null || player.rightController == null)
            {
                ClearHands();
                return;
            }

            if (generation != step.PreviewContentGeneration || left == null || right == null
                || !left.Matches(player.leftController) || !right.Matches(player.rightController))
            {
                ClearHands();
                runtime.ResetTrails(ContentKind.Preview);
                left = new Hand(player.leftController, runtime, RuntimeSession.Left, leftColor, shaders);
                right = new Hand(player.rightController, runtime, RuntimeSession.Right, rightColor, shaders);
                left.Visual.Show();
                right.Visual.Show();
                trailOrder.Resize(left.Visual.Trails.Count + right.Visual.Trails.Count);
                generation = step.PreviewContentGeneration;
            }

            SaberTrail? template = left.Visual.StockTrail.HasValue || right.Visual.StockTrail.HasValue
                ? GetStockTemplate() : null;
            float now = Time.unscaledTime;
            left.Update(now, step.PreviewTime, leftColor, template, stockIntensity);
            right.Update(now, step.PreviewTime, rightColor, template, stockIntensity);
            trailOrder.Update(left.Visual, right.Visual);
        }

        private SaberTrail? GetStockTemplate()
        {
            if (stockLoadFailed) return null;
            if (!stockModel.IsValid()) stockModel = Addressables.LoadAssetAsync<GameObject>(StockModel);
            if (!stockModel.IsDone) return null;
            var template = stockModel.Status == AsyncOperationStatus.Succeeded
                ? stockModel.Result.GetComponent<SaberTrail>() : null;
            if (template != null) return template;
            stockLoadFailed = true;
            logger.Warn("ScriptSaber could not load Beat Saber's stock trail for the handheld preview.");
            return null;
        }

        private void ClearHands()
        {
            left?.Dispose();
            right?.Dispose();
            left = right = null;
            trailOrder.Resize(0);
        }

        public void Dispose()
        {
            ClearHands();
            player = null;
            if (stockModel.IsValid()) Addressables.Release(stockModel);
            stockModel = default;
            stockLoadFailed = false;
        }

        private sealed class Hand : IDisposable
        {
            // The gameplay saber anchor has its blade base at the origin and its tip at local +Z (1 m).
            private readonly VRController controller;
            private readonly Transform anchor;
            private readonly SaberMovementData movement = new SaberMovementData();
            private StockTrailAppearance? stock;

            internal Hand(VRController controller, RuntimeSession runtime, uint hand, Color color, SaberShaders shaders)
            {
                this.controller = controller;
                anchor = HandheldAnchor.Anchor(controller);
                // The game parents its laser to this same anchor. Hide the handle's renderers only.
                var renderers = anchor.GetComponentsInChildren<Renderer>(true)
                    .Where(renderer => !renderer.forceRenderingOff
                        && renderer.GetComponentInParent<VRLaserPointer>(true) == null).ToArray();
                int layer = renderers.Length == 0 ? anchor.gameObject.layer : renderers[0].gameObject.layer;
                Visual = new SaberVisual(controller.transform, Pose.identity, renderers, layer, color,
                    runtime, ContentKind.Preview, hand, shaders);
                Visual.SetWorldPose(anchor);
            }

            internal SaberVisual Visual { get; }

            internal bool Matches(VRController current) =>
                controller == current && anchor == HandheldAnchor.Anchor(current) && Visual.IsAlive;

            internal void Update(float now, double previewTime, Color color, SaberTrail? template, float stockIntensity)
            {
                Visual.SetWorldPose(anchor);
                Visual.ApplyPlayerColor(color);
                Vector3 bottom = anchor.position;
                Vector3 top = anchor.TransformPoint(Vector3.forward);
                movement.AddNewData(top, bottom, now);
                float speed = movement.bladeSpeed;
                var sample = new FrameSample
                {
                    Hand = Visual.HandIndex,
                    Time = previewTime,
                    Speed = RuntimeSession.ValidSpeed(speed) ? speed : 0f,
                };
                Visual.Update(sample, now, bottom, top);

                if (stock == null && template != null && Visual.StockTrail is TrailInfo appearance)
                {
                    color.a = stockIntensity;
                    stock = StockTrailAppearance.Preview(template, controller.transform, movement, appearance, color);
                }
                stock?.SyncColor(color);
            }

            public void Dispose()
            {
                stock?.Dispose();
                Visual.Dispose();
            }
        }
    }
}
