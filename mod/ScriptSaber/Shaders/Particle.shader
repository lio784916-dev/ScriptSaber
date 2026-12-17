Shader "ScriptSaber/Particle"
{
    Properties
    {
        [HideInInspector] _GammaOutput ("Gamma output", Float) = 0
        [HideInInspector] _Overlay ("Alpha overlay", Float) = 0
        [HideInInspector] _DstBlend ("Destination blend", Float) = 1
        [HideInInspector] _ColorMask ("Output channels", Float) = 15
    }
    SubShader
    {
        Tags { "RenderType" = "Transparent" "Queue" = "Transparent" }
        Pass
        {
            Name "Particle"
            Blend One [_DstBlend]
            ColorMask [_ColorMask]
            ZTest LEqual
            ZWrite Off
            Cull Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON
            #include "UnityCG.cginc"

            float _GammaOutput, _Overlay;
            struct Attributes
            {
                float4 vertex : POSITION;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                float3 data : TEXCOORD1;
                UNITY_VERTEX_INPUT_INSTANCE_ID
            };
            struct Varyings
            {
                float4 position : SV_POSITION;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                float3 data : TEXCOORD1;
                UNITY_VERTEX_OUTPUT_STEREO
            };
            Varyings Vert(Attributes input)
            {
                Varyings output;
                UNITY_SETUP_INSTANCE_ID(input);
                UNITY_INITIALIZE_OUTPUT(Varyings, output);
                UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);
                output.position = UnityObjectToClipPos(input.vertex);
                output.color = input.color;
                output.uv = input.uv;
                output.data = input.data;
                return output;
            }

            float Mask(float2 uv, float shape)
            {
                float q = max(1 - dot(uv, uv), 0);
                float r = length(uv);
                float fw = max(fwidth(r), 0.01);
                float d = abs(uv.x) + abs(uv.y);
                float dfw = max(fwidth(d), 0.01);
                if (shape < 0.5) return q * q;
                if (shape < 1.5) return 1 - smoothstep(1 - fw, 1, r);
                if (shape < 2.5) return 1 - smoothstep(1 - dfw, 1, d);
                if (shape < 3.5) return pow(q, 1.5);
                return 1 - smoothstep(0.19 - fw, 0.19 + fw, abs(r - 0.81));
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float intensity = input.color.a * Mask(input.uv, input.data.y);
                float3 rgb = input.color.rgb;
                if (_GammaOutput > 0.0)
                    rgb = lerp(12.92 * rgb, 1.055 * pow(rgb, 1.0 / 2.4) - 0.055, step(0.0031308, rgb));
                // First draw accumulates Bloom for both blends. Overlay writes RGB only.
                if (_Overlay > 0.0) return float4(rgb, 1) * intensity;
                return float4(rgb * input.data.z, input.data.x) * intensity;
            }
            ENDCG
        }
    }
    Fallback Off
}
