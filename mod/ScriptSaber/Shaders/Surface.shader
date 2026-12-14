Shader "ScriptSaber/Surface"
{
    Properties
    {
        _BaseColorLinear ("Base color (Linear RGB)", Vector) = (1, 1, 1, 0)
        _StripeParams ("Stripe repeat, axis (U=0, V=1)", Vector) = (0, 0, 0, 0)
        _StripeColorA ("Stripe first color (Linear RGB)", Vector) = (1, 1, 1, 0)
        _StripeColorB ("Stripe second color (Linear RGB)", Vector) = (1, 1, 1, 0)
        _NoiseColorParams ("Noise scale (m), minimum and maximum brightness", Vector) = (0, 1, 1, 0)
        _NoiseColorSeed ("Color noise seed, low and high 16 bits", Vector) = (0, 0, 0, 0)
        _NoiseNormalParams ("Normal noise scale and height (m)", Vector) = (0, 0, 0, 0)
        _NoiseNormalSeed ("Normal noise seed, low and high 16 bits", Vector) = (0, 0, 0, 0)
        _Optics ("Metallic, roughness, Fresnel F0", Vector) = (0, 0.5, 0.04, 0)
        _Emission ("Emission", Float) = 1
        _Bloom ("Bloom weight", Float) = 0
        [HideInInspector] _GammaOutput ("Gamma output", Float) = 0
        [HideInInspector] _SurfaceReflectionCube ("Surface reflection", Cube) = "" {}
        [HideInInspector] _SurfaceReflectionDecode ("Reflection HDR decode", Vector) = (1, 1, 0, 0)
        [HideInInspector] _SurfaceReflectionParams ("Last reflection mip and gain", Vector) = (0, 0, 0, 0)
    }

    SubShader
    {
        Tags { "RenderType" = "Opaque" "Queue" = "Geometry" "DisableBatching" = "True" }

        Pass
        {
            Name "Surface"
            Cull Back
            ZWrite On
            Blend Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON
            #pragma multi_compile _ SS_COLOR_NOISE
            #pragma multi_compile _ SS_NORMAL_NOISE SS_UNLIT
            #include "UnityCG.cginc"

            float4 _BaseColorLinear;
            float4 _StripeParams;
            float4 _StripeColorA;
            float4 _StripeColorB;
            float4 _NoiseColorParams;
            float4x4 _InversePlacement;
            float4 _NoiseColorSeed;
            float4 _NoiseNormalParams;
            float4 _NoiseNormalSeed;
            float4 _Optics;
            float _Emission;
            float _Bloom;
            float _GammaOutput;
            samplerCUBE _SurfaceReflectionCube;
            float4 _SurfaceReflectionDecode;
            float4 _SurfaceReflectionParams;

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

            static const float BRDF_PI = 3.141592653589793;
            static const float3 VIEW = float3(0.0, 0.0, 1.0);

            float3 DirectLight(float3 baseColor, float3 normal, float3 light, float intensity,
                float a2, float3 f0)
            {
                float noL = saturate(dot(normal, light));
                float noV = saturate(dot(normal, VIEW));
                float3 halfSum = VIEW + light;
                if (noL <= 0.0 || noV <= 0.0 || dot(halfSum, halfSum) < 1e-12)
                    return 0.0;

                float3 halfDir = normalize(halfSum);
                float noH = saturate(dot(normal, halfDir));
                float voH = saturate(dot(VIEW, halfDir));
                float d = (1.0 - noH * noH) + a2 * noH * noH;
                float distribution = a2 / (BRDF_PI * d * d);
                float3 fresnel = f0 + (1.0 - f0) * pow(1.0 - voH, 5.0);
                float gV = noL * sqrt(a2 + (1.0 - a2) * noV * noV);
                float gL = noV * sqrt(a2 + (1.0 - a2) * noL * noL);
                float visibility = 0.5 / max(gV + gL, 1e-6);
                float3 diffuse = (1.0 - fresnel) * (1.0 - _Optics.x) * baseColor / BRDF_PI;
                return (diffuse + distribution * visibility * fresnel) * intensity * noL;
            }

            static const float3 SKY = float3(0.62, 0.62, 0.62);
            static const float3 GROUND = float3(0.32, 0.32, 0.32);

            half3 DecodeReflection(half4 data, half4 decode)
            {
                half alpha = decode.w * (data.a - 1.0) + 1.0;
                if (_GammaOutput > 0.0)
                    return (decode.x * alpha) * data.rgb;
                return (decode.x * pow(alpha, decode.y)) * data.rgb;
            }

            float3 Hemisphere(float directionY)
            {
                return lerp(GROUND, SKY, 0.5 + 0.5 * directionY);
            }

            float3 EnvironmentLight(float3 baseColor, float3 normal, float3 f0,
                float3 worldNormal, float3 objectPosition)
            {
                float3 view = float3(0.0, 0.0, 1.0);
                float noV = saturate(dot(normal, view));
                float roughness = _Optics.y;
                float3 environment;
                [branch]
                if (_SurfaceReflectionParams.y > 0.0)
                {
                    float3 worldPosition = mul(unity_ObjectToWorld, float4(objectPosition, 1.0)).xyz;
                    float3 worldView = normalize(UnityWorldSpaceViewDir(worldPosition));
                    float3 worldReflection = reflect(-worldView, worldNormal);
                    float mip = roughness * (1.7 - 0.7 * roughness) * _SurfaceReflectionParams.x;
                    float4 reflectedColor = texCUBElod(_SurfaceReflectionCube, float4(worldReflection, mip));
                    environment = DecodeReflection(reflectedColor, _SurfaceReflectionDecode);
                    if (_GammaOutput > 0.0)
                        environment = float3(GammaToLinearSpaceExact(environment.r),
                            GammaToLinearSpaceExact(environment.g), GammaToLinearSpaceExact(environment.b));
                    environment *= _SurfaceReflectionParams.y;
                }
                else
                {
                    float3 reflection = reflect(-view, normal);
                    environment = lerp(Hemisphere(reflection.y), (SKY + GROUND) * 0.5, roughness);
                }
                float4 r = roughness * float4(-1.0, -0.0275, -0.572, 0.022)
                    + float4(1.0, 0.0425, 1.04, -0.04);
                float a004 = min(r.x * r.x, exp2(-9.28 * noV)) * r.x + r.y;
                float2 ab = float2(-1.04, 1.04) * a004 + r.zw;
                return (1.0 - _Optics.x) * baseColor * Hemisphere(normal.y) + environment * (f0 * ab.x + ab.y);
            }

            float3 LightSurface(float3 baseColor, float3 normal, float3 worldNormal, float3 objectPosition)
            {
                float a = max(_Optics.y * _Optics.y, 0.0025);
                float a2 = a * a;
                float3 f0 = lerp(_Optics.zzz, baseColor, _Optics.x);
                return EnvironmentLight(baseColor, normal, f0, worldNormal, objectPosition)
                    + DirectLight(baseColor, normal, normalize(float3(-0.35, 0.65, 0.75)), 2.0, a2, f0)
                    + DirectLight(baseColor, normal, normalize(float3(0.65, -0.4, 0.15)), 0.55, a2, f0);
            }

            float LinearToSrgbChannel(float value)
            {
                return value <= 0.0031308 ? 12.92 * value : 1.055 * pow(value, 1.0 / 2.4) - 0.055;
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float3 rgb = _BaseColorLinear.rgb;
                if (_StripeParams.x > 0.0)
                    rgb *= StripeColor(input.uv);

                #if defined(SS_COLOR_NOISE) || defined(SS_NORMAL_NOISE)
                float3 local = mul(_InversePlacement, float4(input.objectPosition, 1.0)).xyz;
                float4 noise;
                #endif
                #if defined(SS_COLOR_NOISE)
                uint noiseSeed = UnpackSeed(_NoiseColorSeed.xy);
                noise = SampleNoise(local, _NoiseColorParams.x, noiseSeed);
                rgb *= lerp(_NoiseColorParams.y, _NoiseColorParams.z, noise.x);
                #endif

                #if !defined(SS_UNLIT)
                float3 normal = normalize(input.objectNormal);
                #if defined(SS_NORMAL_NOISE)
                uint normalSeed = UnpackSeed(_NoiseNormalSeed.xy);
                #if defined(SS_COLOR_NOISE)
                if (_NoiseNormalParams.x != _NoiseColorParams.x || normalSeed != noiseSeed)
                #endif
                    noise = SampleNoise(local, _NoiseNormalParams.x, normalSeed);
                float3 gradient = mul(noise.yzw, (float3x3)_InversePlacement);
                normal = PerturbNormal(normal, gradient, _NoiseNormalParams.x, _NoiseNormalParams.y);
                #endif
                float3 worldNormal = UnityObjectToWorldNormal(normal);
                float3 viewNormal = normalize(mul((float3x3)UNITY_MATRIX_V, worldNormal));
                rgb = LightSurface(rgb, viewNormal, worldNormal, input.objectPosition);
                #endif

                rgb *= _Emission;
                if (_GammaOutput > 0.0)
                    rgb = float3(LinearToSrgbChannel(rgb.r), LinearToSrgbChannel(rgb.g), LinearToSrgbChannel(rgb.b));
                return float4(rgb, _Bloom);
            }
            ENDCG
        }
    }

    Fallback Off
}
