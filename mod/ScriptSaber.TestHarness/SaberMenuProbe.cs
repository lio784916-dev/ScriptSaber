using System;
using System.Collections;
using System.IO;
using System.Linq;
using System.Reflection;
using IPA.Utilities;
using ScriptSaber.Interop;
using UnityEngine;
using UnityEngine.UI;
using TMPro;

namespace ScriptSaber.TestHarness
{
    internal static class SaberMenuProbe
    {
        private const string FileName = "menu-check.scriptsaber";

        internal static IEnumerator OpenSolo(float deadline)
        {
            MainMenuViewController main = UnityEngine.Object.FindObjectOfType<MainMenuViewController>();
            if (main == null) throw new InvalidDataException("The main menu was not found.");
            var soloButton = (Button)GetField(main, "_soloButton");
            if (!soloButton.gameObject.activeInHierarchy || !soloButton.interactable)
                throw new InvalidDataException("The Solo button is unavailable.");
            soloButton.onClick.Invoke();

            object? menu = null;
            object? setup = null;
            bool ready = false;
            while (Time.realtimeSinceStartup < deadline)
            {
                setup = Setup();
                menu = Menus(setup).FirstOrDefault(item => (string)Get(item, "Name") == "ScriptSaber");
                if (menu != null && GetFieldOrNull(menu, "tab") is Component tab
                    && (bool)Get(tab, "IsVisible")) { ready = true; break; }
                yield return null;
            }
            if (!ready || menu == null || setup == null || !(GetFieldOrNull(menu, "tab") is Component))
                throw new TimeoutException("The ScriptSaber tab did not appear in Solo gameplay setup.");
            var modsTab = (Transform)GetField(setup, "modsTab");
            Component outerTab = modsTab.GetComponent(BsmlType("BeatSaberMarkupLanguage.Components.Tab"));
            SelectTab(outerTab);
            yield return null;
            SelectTab((Component)GetField(menu, "tab"));
            yield return null;
            if (!((GameObject)GetField(menu, "tabObject")).activeInHierarchy)
                throw new InvalidDataException("The ScriptSaber tab is not visible after selection in Solo.");
        }

        private static Type BsmlType(string name) => AppDomain.CurrentDomain.GetAssemblies()
            .Single(assembly => assembly.GetName().Name == "BSML").GetType(name, true)!;

        private static object Setup() => BsmlType("BeatSaberMarkupLanguage.GameplaySetup.GameplaySetup")
            .GetProperty("Instance", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy)!.GetValue(null)!;

        private static object[] Menus(object setup) => ((IEnumerable)GetField(setup, "menus")).Cast<object>().ToArray();

        private static void SelectTab(Component tab)
        {
            object selector = Get(tab, "Selector");
            var tabs = ((IEnumerable)GetField(selector, "tabs")).Cast<object>()
                .Where(item => (bool)Get(item, "IsVisible")).ToArray();
            int index = Array.IndexOf(tabs, tab);
            if (index < 0) throw new InvalidDataException("The requested gameplay tab is not visible.");
            int pageCount = (int)Get(selector, "PageCount");
            if (pageCount > 0)
            {
                int targetPage = index / pageCount;
                int currentPage = (int)GetField(selector, "currentPage");
                string direction = currentPage < targetPage ? "PageRight" : "PageLeft";
                MethodInfo page = selector.GetType().GetMethod(direction, BindingFlags.Instance | BindingFlags.NonPublic)!;
                for (int remaining = Math.Abs(targetPage - currentPage); remaining > 0; remaining--)
                    page.Invoke(selector, null);
                if ((int)GetField(selector, "currentPage") != targetPage)
                    throw new InvalidDataException("The gameplay tab selector did not reach the requested page.");
                index %= pageCount;
            }
            object control = Get(selector, "TextSegmentedControl");
            control.GetType().GetMethod("SelectCellWithNumber")!.Invoke(control, new object[] { index });
            selector.GetType().GetMethod("TabSelected", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)!
                .Invoke(selector, new[] { control, (object)index });
        }

        private static Button FindButton(GameObject tab, string text, int occurrence = 0)
        {
            Button? button = tab.GetComponentsInChildren<Button>(true)
                .Where(item => item.GetComponentsInChildren<TMP_Text>(true).Any(label => label.text == text))
                .Skip(occurrence).FirstOrDefault();
            return button != null ? button : throw new InvalidDataException("Missing BSML button: " + text);
        }

        internal sealed class Measurements
        {
            public float[] HorizontalGaps { get; set; } = Array.Empty<float>();
            public float[] VerticalGaps { get; set; } = Array.Empty<float>();
            public int PreviewPartCount { get; set; }
            public bool PreviewRestored { get; set; }
            public bool LaserPreserved { get; set; }
        }

        internal static double[] Run(string mode, byte[] source, out Measurements measurements)
        {
            if (mode != "save" && mode != "restore")
                throw new InvalidDataException("SCRIPTSABER_VERIFY_MENU must be save or restore.");

            string directory = Path.Combine(UnityGame.UserDataPath, "ScriptSaber");
            string path = Path.Combine(directory, FileName);
            if (mode == "save")
            {
                Directory.CreateDirectory(directory);
                File.WriteAllBytes(path, source);
            }
            else if (!File.ReadAllBytes(path).SequenceEqual(source))
                throw new InvalidDataException("The saved menu fixture does not match the requested source.");

            // The CLI stages the probe input as the legacy file too. Remove that copy
            // so only the menu selection can provide the expected gameplay source.
            string legacy = Path.Combine(directory, "active.scriptsaber");
            if (File.Exists(legacy))
            {
                if (!File.ReadAllBytes(legacy).SequenceEqual(source))
                    throw new InvalidDataException("The legacy menu probe input was not staged by the CLI.");
                File.Delete(legacy);
            }

            var definition = new SaberDefinitionBuffer();
            if (definition.Open(source) != null) throw new InvalidDataException("The menu fixture is invalid.");
            var parameters = definition.ReadParameters();
            if (parameters.Count == 0) throw new InvalidDataException("The menu fixture must have parameters.");
            double[] expected = parameters.Select(parameter => Math.Min(parameter.Max, parameter.Default + parameter.Step)).ToArray();
            for (int index = 0; index < parameters.Count; index++)
                if (expected[index] <= parameters[index].Default)
                    throw new InvalidDataException("Every fixture parameter must be able to increase.");

            object menu = Menus(Setup()).Single(item => (string)Get(item, "Name") == "ScriptSaber");
            if ((string)Get(menu, "Resource") != "ScriptSaber.SaberSettings.bsml"
                || !ReferenceEquals(Get(menu, "Assembly"), typeof(Plugin).Assembly)
                || Get(menu, "MenuType").ToString() != "Solo")
                throw new InvalidDataException("The registered Solo tab does not reference the ScriptSaber markup.");
            object host = Get(menu, "Host");
            var tabObject = (GameObject)GetField(menu, "tabObject");
            if (!tabObject.activeInHierarchy) throw new InvalidDataException("The Solo tab is not active.");
            Canvas.ForceUpdateCanvases();
            void Click(string text, int occurrence = 0)
            {
                Button button = FindButton(tabObject, text, occurrence);
                if (!button.gameObject.activeInHierarchy || !button.interactable)
                    throw new InvalidDataException("The BSML button is not active: " + text);
                button.onClick.Invoke();
            }

            var tabRect = (RectTransform)tabObject.transform;
            Rect tabBounds = tabRect.rect;
            foreach (string text in new[] { "Refresh files", ">", "Reset", "+", "Apply" })
            {
                Bounds bounds = RectTransformUtility.CalculateRelativeRectTransformBounds(tabRect, FindButton(tabObject, text).transform);
                if (bounds.size.x <= 0 || bounds.min.x < tabBounds.xMin - 0.5f || bounds.max.x > tabBounds.xMax + 0.5f)
                    throw new InvalidDataException($"The {text} button exceeds the width of the left panel. "
                        + $"Button X: {bounds.min.x} to {bounds.max.x}; panel X: {tabBounds.xMin} to {tabBounds.xMax}.");
            }
            Bounds RectBounds(Transform element)
            {
                var rect = element as RectTransform ?? throw new InvalidDataException("A menu element has no rectangle.");
                var corners = new Vector3[4];
                rect.GetWorldCorners(corners);
                var result = new Bounds(tabRect.InverseTransformPoint(corners[0]), Vector3.zero);
                for (int i = 1; i < corners.Length; i++) result.Encapsulate(tabRect.InverseTransformPoint(corners[i]));
                return result;
            }
            Bounds decrease = RectBounds(FindButton(tabObject, "-").transform);
            Bounds reset = RectBounds(FindButton(tabObject, "Reset").transform);
            Bounds increase = RectBounds(FindButton(tabObject, "+").transform);
            Bounds refresh = RectBounds(FindButton(tabObject, "Refresh files").transform);
            Bounds apply = RectBounds(FindButton(tabObject, "Apply").transform);
            TMP_Text parameterHeading = tabObject.GetComponentsInChildren<TMP_Text>(true)
                .Single(label => label.text == "Parameter");
            Bounds heading = RectBounds(parameterHeading.transform);
            measurements = new Measurements
            {
                HorizontalGaps = new[] { reset.min.x - decrease.max.x, increase.min.x - reset.max.x },
                VerticalGaps = new[] { refresh.min.y - heading.max.y,
                    Math.Min(decrease.min.y, Math.Min(reset.min.y, increase.min.y)) - apply.max.y },
            };
            if (measurements.HorizontalGaps.Any(gap => gap < 1.5f)
                || measurements.VerticalGaps[0] < 6.9f || measurements.VerticalGaps[1] < 4.6f)
                throw new InvalidDataException("The Solo tab spacing is too small. Horizontal: "
                    + string.Join(", ", measurements.HorizontalGaps) + "; vertical: "
                    + string.Join(", ", measurements.VerticalGaps));

            Click("Refresh files");
            if (mode == "save")
            {
                int limit = new SaberLibrary(directory).ListFiles().Count + 1;
                while ((string)Get(host, "FileLabel") != FileName && limit-- > 0) Click(">");
                if ((string)Get(host, "FileLabel") != FileName) throw new InvalidDataException("The fixture is absent from the menu.");
            }
            if ((string)Get(host, "FileLabel") != FileName)
                throw new InvalidDataException("The menu did not display the selected saber.");

            void CheckParameter(int index, double value)
            {
                SaberParameter parameter = parameters[index];
                string label = (string)Get(host, "ValueLabel");
                string expectedText = FormatValue(value, parameter.Dimension);
                TMP_Text[] labels = tabObject.GetComponentsInChildren<TMP_Text>();
                if ((string)Get(host, "ParameterLabel") != parameter.Label
                    || !label.StartsWith(expectedText + "  (", StringComparison.Ordinal)
                    || !labels.Any(text => text.text == label)
                    || !labels.Any(text => text.text == FileName)
                    || !labels.Any(text => text.text == parameter.Label))
                    throw new InvalidDataException("The left tab did not render the expected parameter and value: " + label);
            }

            for (int index = 0; index < parameters.Count; index++)
            {
                if (mode == "save")
                {
                    Click("Reset");
                    CheckParameter(index, parameters[index].Default);
                    Click("+");
                    CheckParameter(index, expected[index]);
                    Click("-");
                    CheckParameter(index, parameters[index].Default);
                    Click("Reset");
                    Click("+");
                }
                CheckParameter(index, expected[index]);
                if (index + 1 < parameters.Count) Click(">", 1);
            }
            return expected;
        }

        internal static IEnumerator VerifyPreview(string mode, byte[] source, double[] values, Measurements measurements)
        {
            yield return null;
            Type pointerType = AppDomain.CurrentDomain.GetAssemblies()
                .Select(assembly => assembly.GetType("VRUIControls.VRPointer"))
                .First(type => type != null)!;
            Component pointer = Resources.FindObjectsOfTypeAll(pointerType).OfType<Component>()
                .Single(item => item.gameObject.activeInHierarchy && item.gameObject.scene.name == "MainMenu");
            var controller = GetField(pointer, "_lastSelectedVrController") as VRController
                ?? throw new InvalidDataException("The menu pointer has no selected controller.");
            Transform anchor = controller.viewAnchorTransform;
            if (anchor == null) throw new InvalidDataException("The selected controller has no view anchor.");
            Renderer[] stock = new[] { "Glowing", "Normal", "FakeGlow0", "FakeGlow1" }
                .Select(name => anchor.Find(name)?.GetComponent<Renderer>()
                    ?? throw new InvalidDataException("Missing stock menu handle renderer: " + name)).ToArray();
            Transform laser = anchor.Find("VRLaserPointer(Clone)")
                ?? throw new InvalidDataException("The active controller has no laser.");
            Renderer[] laserRenderers = laser.GetComponentsInChildren<Renderer>(true);
            if (laserRenderers.Length == 0) throw new InvalidDataException("The laser has no renderers.");
            bool laserActive = laser.gameObject.activeSelf;
            bool[] laserEnabled = laserRenderers.Select(renderer => renderer.enabled).ToArray();
            bool[] laserForcedOff = laserRenderers.Select(renderer => renderer.forceRenderingOff).ToArray();
            if (!laserActive || !laserEnabled.All(enabled => enabled) || laserForcedOff.Any(forcedOff => forcedOff))
                throw new InvalidDataException("The laser was not visible with the menu preview active.");
            void CheckLaser()
            {
                if (anchor.Find("VRLaserPointer(Clone)") != laser || laser.gameObject.activeSelf != laserActive
                    || !laser.GetComponentsInChildren<Renderer>(true).SequenceEqual(laserRenderers)
                    || !laserRenderers.Select(renderer => renderer.enabled).SequenceEqual(laserEnabled)
                    || !laserRenderers.Select(renderer => renderer.forceRenderingOff).SequenceEqual(laserForcedOff))
                    throw new InvalidDataException("The menu preview changed the laser.");
            }
            var definition = new SaberDefinitionBuffer();
            if (definition.Open(source, values) != null)
                throw new InvalidDataException("The preview expectation could not be opened.");
            var parts = definition.BuildMeshes();
            void CheckShown()
            {
                Transform root = anchor.Find("ScriptSaber menu saber")
                    ?? throw new InvalidDataException("The menu saber preview is missing.");
                if (!root.gameObject.activeSelf || root.localPosition.sqrMagnitude > 1e-10f
                    || Quaternion.Angle(root.localRotation, Quaternion.identity) > 0.01f
                    || (root.localScale - Vector3.one).sqrMagnitude > 1e-10f)
                    throw new InvalidDataException("The menu saber preview has the wrong pose or is inactive.");
                MeshFilter[] filters = root.GetComponentsInChildren<MeshFilter>(true);
                if (filters.Length != parts.Count) throw new InvalidDataException("The menu preview has the wrong part count.");
                foreach (NamedMesh part in parts)
                {
                    MeshFilter filter = filters.SingleOrDefault(item => item.gameObject.name == part.Name)
                        ?? throw new InvalidDataException("The menu preview is missing part: " + part.Name);
                    Mesh mesh = filter.sharedMesh;
                    if (mesh == null || mesh.vertexCount != part.Mesh.Vertices.Count)
                        throw new InvalidDataException("The menu preview has the wrong mesh: " + part.Name);
                    var min = new Vector3(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity);
                    var max = new Vector3(float.NegativeInfinity, float.NegativeInfinity, float.NegativeInfinity);
                    foreach (MeshVertex vertex in part.Mesh.Vertices)
                    {
                        var point = new Vector3(vertex.X, vertex.Y, vertex.Z);
                        min = Vector3.Min(min, point); max = Vector3.Max(max, point);
                    }
                    if ((mesh.bounds.min - min).sqrMagnitude > 1e-10f || (mesh.bounds.max - max).sqrMagnitude > 1e-10f)
                        throw new InvalidDataException("The menu preview bounds do not match the selected parameters: " + part.Name);
                }
                if (stock.Any(renderer => !renderer.forceRenderingOff))
                    throw new InvalidDataException("The stock menu handle was not hidden.");
                CheckLaser();
            }
            CheckShown();
            object setup = Setup();
            object menu = Menus(setup).Single(item => (string)Get(item, "Name") == "ScriptSaber");
            if (mode == "save")
            {
                var tabObject = (GameObject)GetField(menu, "tabObject");
                Button apply = FindButton(tabObject, "Apply");
                if (!apply.gameObject.activeInHierarchy || !apply.interactable)
                    throw new InvalidDataException("Apply is unavailable after previewing the unsaved settings.");
                apply.onClick.Invoke();
            }
            string directory = Path.Combine(UnityGame.UserDataPath, "ScriptSaber");
            var reloaded = new SaberLibrary(directory);
            if (reloaded.SelectedFile != FileName || !reloaded.Read(FileName).Values.SequenceEqual(values))
                throw new InvalidDataException("The previewed selection and values were not persisted.");

            var vanillaTab = (Transform)GetField(setup, "vanillaTab");
            SelectTab(vanillaTab.GetComponent(BsmlType("BeatSaberMarkupLanguage.Components.Tab")));
            yield return null;
            Transform? hidden = anchor.Find("ScriptSaber menu saber");
            if (hidden != null && hidden.gameObject.activeSelf)
                throw new InvalidDataException("The menu saber remains active outside the ScriptSaber tab.");
            if (stock.Any(renderer => renderer.forceRenderingOff))
                throw new InvalidDataException("The stock menu handle was not restored outside the ScriptSaber tab.");
            CheckLaser();
            var modsTab = (Transform)GetField(setup, "modsTab");
            SelectTab(modsTab.GetComponent(BsmlType("BeatSaberMarkupLanguage.Components.Tab")));
            yield return null;
            SelectTab((Component)GetField(menu, "tab"));
            yield return null;
            CheckShown();
            measurements.PreviewPartCount = parts.Count;
            measurements.PreviewRestored = true;
            measurements.LaserPreserved = true;
        }

        private static string FormatValue(double value, SaberParameterDimension dimension)
        {
            string suffix;
            switch (dimension)
            {
                case SaberParameterDimension.Length: value *= 1000; suffix = " mm"; break;
                case SaberParameterDimension.Time: value *= 1000; suffix = " ms"; break;
                case SaberParameterDimension.Angle: suffix = " deg"; break;
                case SaberParameterDimension.Speed: suffix = " m/s"; break;
                default: suffix = ""; break;
            }
            return value.ToString("G9", System.Globalization.CultureInfo.InvariantCulture) + suffix;
        }

        private static object Get(object target, string name) =>
            target.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)?.GetValue(target)
            ?? throw new InvalidDataException("Missing BSML property or value: " + name);

        private static object? GetFieldOrNull(object target, string name) =>
            target.GetType().GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)?.GetValue(target);

        private static object GetField(object target, string name) => GetFieldOrNull(target, name)
            ?? throw new InvalidDataException("Missing BSML field or value: " + name);
    }
}
