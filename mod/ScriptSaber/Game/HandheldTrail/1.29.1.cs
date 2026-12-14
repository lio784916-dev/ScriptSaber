// TryGet returns false while loading, or true with a null template if unavailable.
using System;
using UnityEngine;

namespace ScriptSaber.Game
{
    internal sealed class HandheldTrail : IDisposable
    {
        // Gameplay loads the prefab, but the initial menu may not. Keep the asset across scene changes.
        private static SaberTrail? stock;

        internal static void OnModelInitialized() => Capture();

        private static void Capture()
        {
            if (stock != null) return;
            try
            {
                foreach (var trail in Resources.FindObjectsOfTypeAll<SaberTrail>())
                {
                    if (trail == null || trail.gameObject.scene.IsValid() || trail.name != "BasicSaberModel") continue;
                    if (GameMembers.RendererPrefab(trail) == null) continue;
                    stock = trail;
                    break;
                }
            }
            catch (UnityException)
            {
                // The preview reports an unavailable template without interrupting gameplay.
            }
        }

        internal bool TryGet(out SaberTrail? template)
        {
            Capture();
            template = stock;
            return true;
        }

        public void Dispose() { }
    }
}
