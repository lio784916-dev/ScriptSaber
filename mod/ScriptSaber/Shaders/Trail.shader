Shader "ScriptSaber/Trail"
{
    Properties
    {
        [HideInInspector] _Sections ("Trail sections", 2D) = "black" {}
        _TintLinear ("Linear tint and emission", Vector) = (1, 1, 1, 1)
        [HideInInspector] _GammaOutput ("Gamma output", Float) = 0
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
    Texture2D<float4> _Sections;

    struct Attributes
    {
        #if defined(EXHIBIT_RIBBON)
        float4 vertex : POSITION;
        float4 tangent : TANGENT;
        float4 color : COLOR;
        float2 uv : TEXCOORD0;
        #else
        uint id : SV_VertexID;
        #endif
        UNITY_VERTEX_INPUT_INSTANCE_ID
    };

    struct Varyings
    {
        float4 clipPosition : SV_POSITION;
        float4 color : COLOR;
        float bloomAlpha : TEXCOORD0;
        UNITY_VERTEX_OUTPUT_STEREO
    };

    Varyings Vert(Attributes input)
    {
        Varyings output;
        UNITY_SETUP_INSTANCE_ID(input);
        UNITY_INITIALIZE_OUTPUT(Varyings, output);
        UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(output);

        #if defined(EXHIBIT_RIBBON)
        float4 tangent = input.tangent;
        tangent.w *= length(unity_ObjectToWorld._m00_m10_m20);
        output.clipPosition = TrailClipPosition(input.vertex, tangent);
        output.color = input.color;
        output.bloomAlpha = input.uv.x;
        #else
        uint interval = input.id >> 2;
        if (_Sections.Load(int3(0, interval + 1, 0)).w == 0.0)
        {
            output.clipPosition = float4(0.0, 0.0, 0.0, 1.0);
            return output;
        }
        uint row = interval + ((input.id >> 1) & 1);
        uint second = input.id & 1;
        float4 vertex = _Sections.Load(int3(second, row, 0));
        float4 tangent = _Sections.Load(int3(2, row, 0));
        tangent.w *= second ? 1.0 : -1.0;
        output.clipPosition = TrailClipPosition(vertex, tangent);
        output.color = _Sections.Load(int3(3, row, 0));
        output.bloomAlpha = _Sections.Load(int3(1, row, 0)).w;
        #endif
        return output;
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
            #pragma multi_compile _ EXHIBIT_RIBBON

            float4 _TintLinear;
            float _GammaOutput;
            float _BloomMask;

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float3 rgb = input.color.rgb * _TintLinear.rgb * _TintLinear.w;
                if (_GammaOutput > 0.0)
                    rgb = lerp(12.92 * rgb, 1.055 * pow(rgb, 1.0 / 2.4) - 0.055, step(0.0031308, rgb));
                float a = _BloomMask > 0.0 ? 1.0 : input.bloomAlpha;
                return float4(rgb, a) * input.color.a;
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
            #pragma multi_compile _ EXHIBIT_RIBBON

            float4 Frag(Varyings input) : SV_Target
            {
                UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(input);
                float bloom = input.bloomAlpha * input.color.a;
                return float4(0.0, 0.0, 0.0, bloom);
            }
            ENDCG
        }
    }

    Fallback Off
}
