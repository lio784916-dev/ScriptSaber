using System;
using System.Collections.Generic;
using UnityEngine;

namespace ScriptSaber.Sabers
{
    internal sealed class SaberTrailOrder
    {
        private struct Entry
        {
            internal SaberTrailVisual? Trail;
            internal uint Hand;
            internal int Definition;
            internal float Distance;
        }

        private Entry[] entries = Array.Empty<Entry>();

        internal void Resize(int count) => entries = count == 0 ? Array.Empty<Entry>() : new Entry[count];

        /// <summary>
        /// Orders every Custom trail from the farthest to the nearest mesh center.
        /// Equal distances prefer the left hand and then the definition order.
        /// </summary>
        internal void Update(SaberVisual? left, SaberVisual? right)
        {
            if (entries.Length == 0) return;
            Camera? camera = (left ?? right)?.TrailCamera;
            if (camera == null)
                return;

            Vector3 eye = camera.transform.position;
            int count = AddTrailEntries(left, eye, 0);
            count = AddTrailEntries(right, eye, count);
            if (count == 0)
                return;

            for (int index = 1; index < count; index++)
            {
                Entry entry = entries[index];
                int previous = index - 1;
                while (previous >= 0 && CompareTrailOrder(entry, entries[previous]) < 0)
                {
                    entries[previous + 1] = entries[previous];
                    previous--;
                }
                entries[previous + 1] = entry;
            }
            for (int index = 0; index < count; index++)
                entries[index].Trail!.SetSortingOrder(index);
        }

        private int AddTrailEntries(SaberVisual? visual, Vector3 eye, int count)
        {
            if (visual == null)
                return count;
            IReadOnlyList<SaberTrailVisual> trails = visual.Trails;
            for (int index = 0; index < trails.Count; index++)
            {
                if (count == entries.Length)
                    throw new InvalidOperationException("The trail order buffer is too small.");
                SaberTrailVisual trail = trails[index];
                entries[count++] = new Entry
                {
                    Trail = trail,
                    Hand = visual.HandIndex,
                    Definition = index,
                    Distance = trail.DistanceSquaredTo(eye),
                };
            }
            return count;
        }

        private static int CompareTrailOrder(Entry first, Entry second)
        {
            int comparison = second.Distance.CompareTo(first.Distance);
            if (comparison != 0)
                return comparison;
            comparison = first.Hand.CompareTo(second.Hand);
            return comparison != 0 ? comparison : first.Definition.CompareTo(second.Definition);
        }
    }
}
