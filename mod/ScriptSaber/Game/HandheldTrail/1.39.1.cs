// TryGet returns false while loading, or true with a null template if unavailable.
using System;
using UnityEngine;
using UnityEngine.AddressableAssets;
using UnityEngine.ResourceManagement.AsyncOperations;

namespace ScriptSaber.Game
{
    internal sealed class HandheldTrail : IDisposable
    {
        private const string StockModel = "Assets/Prefabs/Sabers/BasicSaberModel.prefab";
        private AsyncOperationHandle<GameObject> model;

        internal static void OnModelInitialized() { }

        internal bool TryGet(out SaberTrail? template)
        {
            if (!model.IsValid()) model = Addressables.LoadAssetAsync<GameObject>(StockModel);
            template = model.IsDone && model.Status == AsyncOperationStatus.Succeeded
                ? model.Result.GetComponent<SaberTrail>() : null;
            return model.IsDone;
        }

        public void Dispose()
        {
            if (model.IsValid()) Addressables.Release(model);
            model = default;
        }
    }
}
