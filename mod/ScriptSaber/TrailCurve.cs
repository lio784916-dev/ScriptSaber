using UnityEngine;

namespace ScriptSaber
{
    internal readonly struct TrailPose
    {
        internal TrailPose(float time, Vector3 bottom, Vector3 axis)
        {
            Time = time;
            Bottom = bottom;
            Axis = axis;
        }

        internal float Time { get; }
        internal Vector3 Bottom { get; }
        internal Vector3 Axis { get; }
        internal Vector3 PointAt(float z) => Bottom + Axis * z;
    }

    internal readonly struct TrailCurve
    {
        private readonly TrailPose first;
        private readonly TrailPose last;
        private readonly Vector3 bottomStartTangent;
        private readonly Vector3 bottomEndTangent;
        private readonly Vector3 axisStartTangent;
        private readonly Vector3 axisEndTangent;
        private readonly Vector3 axisControl1;
        private readonly Vector3 axisControl2;

        internal TrailCurve(TrailPose? before, TrailPose first, TrailPose last, TrailPose? after)
        {
            this.first = first;
            this.last = last;
            float duration = last.Time - first.Time;
            Vector3 bottomVelocity = (last.Bottom - first.Bottom) / duration;
            bottomStartTangent = before.HasValue
                ? Tangent((first.Bottom - before.Value.Bottom) / (first.Time - before.Value.Time), bottomVelocity,
                    first.Time - before.Value.Time, duration)
                : bottomVelocity;
            bottomEndTangent = after.HasValue
                ? Tangent(bottomVelocity, (after.Value.Bottom - last.Bottom) / (after.Value.Time - last.Time),
                    duration, after.Value.Time - last.Time)
                : bottomVelocity;

            Vector3 startVelocity = Log(first.Axis, last.Axis) / duration;
            Vector3 endVelocity = -Log(last.Axis, first.Axis) / duration;
            Vector3 startTangent = before.HasValue
                ? Tangent(-Log(first.Axis, before.Value.Axis) / (first.Time - before.Value.Time), startVelocity,
                    first.Time - before.Value.Time, duration)
                : startVelocity;
            Vector3 endTangent = after.HasValue
                ? Tangent(endVelocity, Log(last.Axis, after.Value.Axis) / (after.Value.Time - last.Time),
                    duration, after.Value.Time - last.Time)
                : endVelocity;
            axisStartTangent = startTangent * duration;
            axisEndTangent = endTangent * duration;
            axisControl1 = Exp(first.Axis, axisStartTangent / 3f);
            axisControl2 = Exp(last.Axis, -axisEndTangent / 3f);
        }

        internal TrailPose Evaluate(float u)
        {
            if (u <= 0f) return first;
            if (u >= 1f) return last;
            float duration = last.Time - first.Time;
            Vector3 startTangent = bottomStartTangent * duration;
            Vector3 endTangent = bottomEndTangent * duration;
            Vector3 displacement = last.Bottom - first.Bottom;
            Vector3 bottom = first.Bottom + u * ((u * (3f - 2f * u)) * displacement
                + ((1f - u) * (1f - u)) * startTangent + (u * (u - 1f)) * endTangent);
            return new TrailPose(first.Time + duration * u, bottom, AxisAt(u));
        }

        private Vector3 AxisAt(float u)
        {
            if (u <= 0f) return first.Axis;
            if (u >= 1f) return last.Axis;
            Vector3 a = Slerp(first.Axis, axisControl1, u);
            Vector3 b = Slerp(axisControl1, axisControl2, u);
            Vector3 c = Slerp(axisControl2, last.Axis, u);
            return Slerp(Slerp(a, b, u), Slerp(b, c, u), u);
        }

        internal Vector3 DirectionAt(float u, float z)
        {
            float duration = last.Time - first.Time;
            Vector3 displacement = last.Bottom - first.Bottom;
            Vector3 bottomDerivative = (6f * u * (1f - u)) * displacement
                + (duration * ((3f * u - 4f) * u + 1f)) * bottomStartTangent
                + (duration * ((3f * u - 2f) * u)) * bottomEndTangent;
            Vector3 direction = bottomDerivative;
            if (z != 0f)
                direction += z * AxisDerivative(u);

            // 差分への依存を抑え、接線がゼロの切り返しでも幅方向を決められるようにする。
            if (direction.sqrMagnitude <= 1e-10f)
                direction = displacement + z * (last.Axis - first.Axis);

            return direction.normalized;
        }

        private Vector3 AxisDerivative(float u)
        {
            if (u <= 0f) return axisStartTangent;
            if (u >= 1f) return axisEndTangent;
            const float step = 0.02f;
            float from = Mathf.Max(0f, u - step);
            float to = Mathf.Min(1f, u + step);
            return (AxisAt(to) - AxisAt(from)) / (to - from);
        }

        // 同じ節点の両側で同じ接線を使う。停止や反転では接線を抑える。
        private static Vector3 Tangent(Vector3 incoming, Vector3 outgoing, float incomingTime, float outgoingTime)
        {
            float inSpeed = incoming.magnitude;
            float outSpeed = outgoing.magnitude;
            if (inSpeed < 1e-6f || outSpeed < 1e-6f || Vector3.Dot(incoming, outgoing) <= 0f)
                return Vector3.zero;
            Vector3 tangent = (incoming * outgoingTime + outgoing * incomingTime) / (incomingTime + outgoingTime);
            return Vector3.ClampMagnitude(tangent, 3f * Mathf.Min(inSpeed, outSpeed));
        }

        // 軸は単位ベクトルで、隣接軸がほぼ正反対の場合は呼び出し側で分割する。
        private static Vector3 Log(Vector3 origin, Vector3 target)
        {
            float dot = Mathf.Clamp(Vector3.Dot(origin, target), -1f, 1f);
            Vector3 perpendicular = target - origin * dot;
            float sine = perpendicular.magnitude;
            if (sine < 1e-6f) return perpendicular;
            return perpendicular * (Mathf.Atan2(sine, dot) / sine);
        }

        private static Vector3 Exp(Vector3 origin, Vector3 tangent)
        {
            float angle = tangent.magnitude;
            if (angle < 1e-6f) return (origin + tangent).normalized;
            return (origin * Mathf.Cos(angle) + tangent * (Mathf.Sin(angle) / angle)).normalized;
        }

        private static Vector3 Slerp(Vector3 from, Vector3 to, float u)
        {
            float dot = Mathf.Clamp(Vector3.Dot(from, to), -1f, 1f);
            if (dot > 0.9995f) return Vector3.Lerp(from, to, u).normalized;
            return Vector3.Slerp(from, to, u).normalized;
        }
    }
}
