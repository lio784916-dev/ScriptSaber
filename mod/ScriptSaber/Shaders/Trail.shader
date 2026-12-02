Shader "ScriptSaber/Trail"
{
    Properties
    {
        _Color ("Base color and Bloom alpha", Color) = (1, 1, 1, 0)
        [HideInInspector] _DstBlend ("Color destination blend", Float) = 10
        [HideInInspector] _ColorMask ("Color pass mask", Float) = 14
        [HideInInspector] _BloomMask ("Bloom pass mask", Float) = 1
    }

    CGINCLUDE
    #include "UnityCG.cginc"

    // Line trails store each section's center twice; tangent.xyz is the line direction and
    // tangent.w the signed half width. Expanding here makes the ribbon face every camera and eye.
    float4 TrailClipPosition(float4 vertex, float4 tangent)
    {
        float3 center = mul(unity_ObjectToWorld, float4(vertex.xyz, 1.0)).xyz;
        if (tangent.w == 0.0)
            return UnityWorldToClipPos(center);

        float3 direction = mul((float3x3)unity_ObjectToWorld, tangent.xyz);
        float3 side = cross(direction, _WorldSpaceCameraPos.xyz - center);
        if (dot(side, side) <= 1e-10)
            side = cross(direction, float3(0.0, 1.0, 0.0));
        if (dot(side, side) <= 1e-10)
            side = float3(1.0, 0.0, 0.0);
        return UnityWorldToClipPos(center + normalize(side) * tangent.w);
    }
    ENDCG

    SubShader
    {
        Tags { "RenderType" = "Transparent" "Queue" = "Transparent" "DisableBatching" = "True" }

        Pass
        {
            Name "Color"
            Blend One [_DstBlend]
            ColorMask [_ColorMask]
            ZWrite Off
            Cull Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON

            float4 _Color;

            struct Attributes
            {
                float4 vertex : POSITION;
                float4 tangent : TANGENT;
                float4 color : COLOR;
                UNITY_VERTEX_INPUT_INSTANCE_ID
            };

            struct Varyings
            {
                float4 clipPosition : SV_POSITION;
                float4 color : COLOR;
                UNITY_VERTEX_OUTPUT_STEREO
            };

            Varyings Vert(Attributes input)
            {
                Varyings output;
                UNITY_SETUP_INSTANCE_ID(input);
                UNITY_INITIALIZE_OUTPUT(Varyings, output);
                UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);
                output.clipPosition = TrailClipPosition(input.vertex, input.tangent);
                output.color = input.color;
                return output;
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float4 value = input.color * _Color;
                return float4(value.rgb, value.a);
            }
            ENDCG
        }

        Pass
        {
            Name "Bloom"
            Blend One One
            ColorMask [_BloomMask]
            ZWrite Off
            Cull Off

            CGPROGRAM
            #pragma target 4.0
            #pragma only_renderers d3d11
            #pragma vertex Vert
            #pragma fragment Frag
            #pragma multi_compile _ STEREO_INSTANCING_ON

            struct Attributes
            {
                float4 vertex : POSITION;
                float4 tangent : TANGENT;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                UNITY_VERTEX_INPUT_INSTANCE_ID
            };

            struct Varyings
            {
                float4 clipPosition : SV_POSITION;
                float4 color : COLOR;
                float2 uv : TEXCOORD0;
                UNITY_VERTEX_OUTPUT_STEREO
            };

            Varyings Vert(Attributes input)
            {
                Varyings output;
                UNITY_SETUP_INSTANCE_ID(input);
                UNITY_INITIALIZE_OUTPUT(Varyings, output);
                UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);
                output.clipPosition = TrailClipPosition(input.vertex, input.tangent);
                output.color = input.color;
                output.uv = input.uv;
                return output;
            }

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float bloom = input.uv.x * input.color.a;
                return float4(0.0, 0.0, 0.0, bloom);
            }
            ENDCG
        }
    }

    Fallback Off
}
