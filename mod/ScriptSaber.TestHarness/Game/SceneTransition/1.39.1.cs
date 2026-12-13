// Subscribe forwards completed transitions with their setup and container until disposal.
using System;
using Zenject;

namespace ScriptSaber.TestHarness.Game
{
    internal sealed class SceneTransition : IDisposable
    {
        private readonly GameScenesManager scenes;
        private readonly Action<ScenesTransitionSetupDataSO, DiContainer> callback;

        private SceneTransition(GameScenesManager scenes, Action<ScenesTransitionSetupDataSO, DiContainer> callback)
        {
            this.scenes = scenes;
            this.callback = callback;
            scenes.transitionDidFinishEvent += Handle;
        }

        internal static IDisposable Subscribe(GameScenesManager scenes, Action<ScenesTransitionSetupDataSO, DiContainer> callback) =>
            new SceneTransition(scenes, callback);

        private void Handle(GameScenesManager.SceneTransitionType type, ScenesTransitionSetupDataSO setup, DiContainer container) =>
            callback(setup, container);

        public void Dispose() => scenes.transitionDidFinishEvent -= Handle;
    }
}
