Shader "ScriptSaber/Surface"
{
    Properties
    {
        _Color ("Base color and bloom alpha", Color) = (1, 1, 1, 0)
        _StripeParams ("Stripe repeat, axis (U=0, V=1)", Vector) = (0, 0, 0, 0)
        _StripeColorA ("Stripe first color", Color) = (1, 1, 1, 1)
        _StripeColorB ("Stripe second color", Color) = (1, 1, 1, 1)
        _NoiseColorParams ("Noise scale (m), minimum and maximum brightness", Vector) = (0, 1, 1, 0)
        _NoiseColorSeed ("Color noise seed, low and high 16 bits", Vector) = (0, 0, 0, 0)
        _NoiseNormalParams ("Normal noise scale and height (m)", Vector) = (0, 0, 0, 0)
        _NoiseNormalSeed ("Normal noise seed, low and high 16 bits", Vector) = (0, 0, 0, 0)
        _MatCapEnabled ("MatCap enabled", Float) = 0
        _MatCapColor ("MatCap base color", Color) = (1, 1, 1, 1)
        _MatCapLight0 ("First light view direction and cosine of width", Vector) = (0, 0, 1, 0)
        _MatCapLight0Color ("First light color", Color) = (1, 1, 1, 1)
        _MatCapLight1 ("Second light view direction and cosine of width", Vector) = (0, 0, 1, 0)
        _MatCapLight1Color ("Second light color", Color) = (1, 1, 1, 1)
        _MatCapLightIntensities ("First and second light intensity", Vector) = (0, 0, 0, 0)
    }

    SubShader
    {
        Tags { "RenderType" = "Opaque" "Queue" = "Geometry" "DisableBatching" = "True" }

        Pass
        {
            Cull Back
            ZWrite On
            Blend Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON
            #include "UnityCG.cginc"

            float4 _Color;
            float4 _StripeParams;
            float4 _StripeColorA;
            float4 _StripeColorB;
            float4 _NoiseColorParams;
            float4 _NoiseColorSeed;
            float4 _NoiseNormalParams;
            float4 _NoiseNormalSeed;
            float _MatCapEnabled;
            float4 _MatCapColor;
            float4 _MatCapLight0;
            float4 _MatCapLight0Color;
            float4 _MatCapLight1;
            float4 _MatCapLight1Color;
            float4 _MatCapLightIntensities;

            struct Attributes
            {
                float4 vertex : POSITION;
                float3 normal : NORMAL;
                float2 uv : TEXCOORD0;
                UNITY_VERTEX_INPUT_INSTANCE_ID
            };

            struct Varyings
            {
                float4 clipPosition : SV_POSITION;
                float3 objectPosition : TEXCOORD0;
                float3 objectNormal : TEXCOORD1;
                float2 uv : TEXCOORD2;
                UNITY_VERTEX_OUTPUT_STEREO
            };

            Varyings Vert(Attributes input)
            {
                Varyings output;
                UNITY_SETUP_INSTANCE_ID(input);
                UNITY_INITIALIZE_OUTPUT(Varyings, output);
                UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);
                output.clipPosition = UnityObjectToClipPos(input.vertex);
                output.objectPosition = input.vertex.xyz;
                output.objectNormal = input.normal;
                output.uv = input.uv;
                return output;
            }

            // Integral of the second stripe's coverage over a unit-period square wave.
            float StripeIntegral(float phase)
            {
                return 0.5 * floor(phase) + max(frac(phase) - 0.5, 0.0);
            }

            float3 StripeColor(float2 uv)
            {
                float repeat = _StripeParams.x;
                float coordinate = _StripeParams.y < 0.5 ? uv.x : uv.y;
                float phase = coordinate * repeat;
                float footprint = fwidth(coordinate) * repeat;
                float coverage = 0.5;
                if (footprint < 1024.0 && abs(phase) < 4194304.0)
                {
                    // Work near zero so an accurate pixel width is retained at large repeats.
                    phase = frac(phase);
                    float width = max(footprint, 0.001);
                    float halfWidth = 0.5 * width;
                    coverage = saturate((StripeIntegral(phase + halfWidth) - StripeIntegral(phase - halfWidth)) / width);
                }
                return lerp(_StripeColorA.rgb, _StripeColorB.rgb, coverage);
            }

            uint UnpackSeed(float2 seed)
            {
                return (uint)seed.x | ((uint)seed.y << 16);
            }

            float LatticeValue(int3 cell, uint seed)
            {
                uint hash = seed
                    ^ (asuint(cell.x) * 0x8da6b343u)
                    ^ (asuint(cell.y) * 0xd8163841u)
                    ^ (asuint(cell.z) * 0xcb1ab31fu);
                hash ^= hash >> 16;
                hash *= 0x85ebca6bu;
                hash ^= hash >> 13;
                hash *= 0xc2b2ae35u;
                hash ^= hash >> 16;
                return (hash >> 8) * (1.0 / 16777215.0);
            }

            // X is value in [0, 1]. YZW is its analytic gradient in lattice coordinates.
            float4 SampleNoise(float3 position, float scale, uint seed)
            {
                float3 latticePosition = position / scale;
                if (!all(abs(latticePosition) < 4194304.0))
                    return float4(0.5, 0.0, 0.0, 0.0);

                int3 cell = (int3)floor(latticePosition);
                float3 fraction = frac(latticePosition);
                float3 blend = fraction * fraction * (3.0 - 2.0 * fraction);
                float3 slope = 6.0 * fraction * (1.0 - fraction);
                float a = LatticeValue(cell, seed);
                float b = LatticeValue(cell + int3(1, 0, 0), seed);
                float c = LatticeValue(cell + int3(0, 1, 0), seed);
                float d = LatticeValue(cell + int3(1, 1, 0), seed);
                float e = LatticeValue(cell + int3(0, 0, 1), seed);
                float f = LatticeValue(cell + int3(1, 0, 1), seed);
                float g = LatticeValue(cell + int3(0, 1, 1), seed);
                float h = LatticeValue(cell + int3(1, 1, 1), seed);

                float ab = lerp(a, b, blend.x);
                float cd = lerp(c, d, blend.x);
                float ef = lerp(e, f, blend.x);
                float gh = lerp(g, h, blend.x);
                float bottom = lerp(ab, cd, blend.y);
                float top = lerp(ef, gh, blend.y);
                float value = lerp(bottom, top, blend.z);
                float3 gradient = float3(
                    lerp(lerp(b - a, d - c, blend.y), lerp(f - e, h - g, blend.y), blend.z),
                    lerp(cd - ab, gh - ef, blend.z),
                    top - bottom);
                return float4(value, gradient * slope);
            }

            float3 PerturbNormal(float3 normal, float3 gradient, float scale, float height)
            {
                float3 tangentGradient = gradient - normal * dot(normal, gradient);
                // Divide both terms by the same value to keep extreme height / scale ratios finite.
                float divisor = max(scale, height);
                float3 shifted = normal * (scale / divisor) - tangentGradient * (height / divisor);
                return dot(shifted, shifted) > 1e-30 ? normalize(shifted) : normal;
            }

            float AngularLight(float3 normal, float4 light)
            {
                // Smooth falloff from full intensity at the center to zero at the angular width.
                // For normalized vectors, squared chord distance is 2 * (1 - cos(angle)).
                float3 offset = normal - light.xyz;
                float radiusSquared = max(2.0 * (1.0 - light.w), 1e-7);
                float weight = saturate(1.0 - dot(offset, offset) / radiusSquared);
                return weight * weight * (3.0 - 2.0 * weight);
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float3 rgb = _Color.rgb;
                if (_StripeParams.x > 0.0)
                    rgb *= StripeColor(input.uv);

                float noiseScale = _NoiseColorParams.x;
                uint noiseSeed = UnpackSeed(_NoiseColorSeed.xy);
                float4 noise = 0.0;
                if (noiseScale > 0.0)
                {
                    noise = SampleNoise(input.objectPosition, noiseScale, noiseSeed);
                    rgb *= lerp(_NoiseColorParams.y, _NoiseColorParams.z, noise.x);
                }

                if (_MatCapEnabled > 0.0)
                {
                    float3 normal = normalize(input.objectNormal);
                    float normalScale = _NoiseNormalParams.x;
                    float normalHeight = _NoiseNormalParams.y;
                    if (normalScale > 0.0 && normalHeight > 0.0)
                    {
                        uint normalSeed = UnpackSeed(_NoiseNormalSeed.xy);
                        if (normalScale != noiseScale || normalSeed != noiseSeed)
                            noise = SampleNoise(input.objectPosition, normalScale, normalSeed);
                        normal = PerturbNormal(normal, noise.yzw, normalScale, normalHeight);
                    }

                    float3 viewNormal = normalize(mul((float3x3)UNITY_MATRIX_V, UnityObjectToWorldNormal(normal)));
                    float3 lighting = _MatCapColor.rgb;
                    lighting += _MatCapLight0Color.rgb * (_MatCapLightIntensities.x * AngularLight(viewNormal, _MatCapLight0));
                    lighting += _MatCapLight1Color.rgb * (_MatCapLightIntensities.y * AngularLight(viewNormal, _MatCapLight1));
                    rgb *= lighting;
                }

                return float4(rgb, _Color.a);
            }
            ENDCG
        }
    }

    Fallback Off
}
