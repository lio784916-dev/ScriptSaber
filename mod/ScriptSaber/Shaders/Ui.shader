Shader "ScriptSaber/Ui"
{
    Properties
    {
        [NoScaleOffset] _Atlas ("Linear R8 SDF atlas", 2D) = "white" {}
        _ClipRect ("Logical clip bounds", Vector) = (0, 0, 0, 0)
        _LinearOutput ("Linear output", Float) = 1
    }

    SubShader
    {
        Tags { "Queue" = "Transparent" "RenderType" = "Transparent" }
        Pass
        {
            Name "UI"
            Blend SrcAlpha OneMinusSrcAlpha
            ColorMask RGB
            ZWrite Off
            Cull Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON
            #include "UnityCG.cginc"

            sampler2D _Atlas;
            float4 _ClipRect;
            float _LinearOutput;

            struct Attributes
            {
                float4 vertex : POSITION;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                float2 logical : TEXCOORD1;
                float2 sdf : TEXCOORD2;
                UNITY_VERTEX_INPUT_INSTANCE_ID
            };

            struct Varyings
            {
                float4 clipPosition : SV_POSITION;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                float2 logical : TEXCOORD1;
                float2 sdf : TEXCOORD2;
                UNITY_VERTEX_OUTPUT_STEREO
            };

            Varyings Vert(Attributes input)
            {
                Varyings output;
                UNITY_SETUP_INSTANCE_ID(input);
                UNITY_INITIALIZE_OUTPUT(Varyings, output);
                UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);
                output.clipPosition = UnityObjectToClipPos(input.vertex);
                output.color = input.color;
                output.uv = input.uv;
                output.logical = input.logical;
                output.sdf = input.sdf;
                return output;
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float2 inset = min(input.logical - _ClipRect.xy, _ClipRect.zw - input.logical);
                float2 clipAlpha = saturate(0.5 + inset / max(fwidth(input.logical), 1e-4));
                float coverage = clipAlpha.x * clipAlpha.y;
                float4 color = input.color;
                if (input.sdf.x > 0)
                {
                    // v=0 addresses the row that the runtime placed first in the raw texture.
                    float distance = tex2D(_Atlas, input.uv).r;
                    float width = max(0.5 * fwidth(distance), 1.0 / 255.0);
                    color.a *= smoothstep(input.sdf.y - width, input.sdf.y + width, distance);
                }
                else
                {
                    // Integrate both edges so a subpixel line can never cover a whole pixel.
                    float2 pixel = max(fwidth(input.uv), 1e-4);
                    float2 box = saturate(0.5 + (-input.sdf - input.uv) / pixel)
                               - saturate(0.5 + ( input.sdf - input.uv) / pixel);
                    coverage = min(coverage, box.x * box.y);
                }
                color.a *= coverage;
                if (_LinearOutput != 0)
                    color.rgb = GammaToLinearSpace(color.rgb);
                return color;
            }
            ENDCG
        }
    }

    Fallback Off
}
