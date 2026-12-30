// The 3dfx card's pixel pipeline: colour = texture and vertex or constant colour, alpha test, fog from a table.
cbuffer Draw : register(b0) {
    float4 constant;
    float4 fog_colour;
    uint4 colour_mode;   // function, factor, local, other
    uint4 alpha_mode;
    uint4 more;          // alpha test, its reference (0-255), fog on, texture there
    float4 size;         // of the texture; z: sharp square pixels (flat pictures)
    float4 fog[16];
};
Texture2D tex : register(t0);
SamplerState wrap_at : register(s0);
SamplerState clamp_at : register(s1);
SamplerState near_at : register(s2);

struct V { float4 pos : POSITION; float4 colour : COLOR; float3 uv : TEXCOORD; };
struct P { float4 pos : SV_Position; float4 colour : COLOR; float3 uv : TEXCOORD; };

P vs_main(V v) { P p; p.pos = v.pos; p.colour = v.colour; p.uv = v.uv; return p; }

float entry(int i) { i = clamp(i, 0, 63); return fog[i >> 2][i & 3]; }
float index_w(int i) { return exp2(3 + (i >> 2)) / (8 - (i & 3)); }

float fog_at(float w) {
    w = clamp(w, 1, 65535);
    int four = (int)floor(log2(w));
    int i = four * 4 + clamp((int)floor(8 - exp2(3 + four) / w), 0, 3);
    float a = index_w(i), b = index_w(i + 1);
    return lerp(entry(i), entry(i + 1), saturate((w - a) / (b - a)));
}

float3 combine3(uint4 m, float3 local, float3 other, float la, float oa, float ta) {
    float3 f = 0;
    uint k = m.y & 7;
    if (k == 1) f = local; else if (k == 2) f = oa; else if (k == 3) f = la; else if (k == 4) f = ta;
    if (m.y & 8) f = 1 - f;
    switch (m.x) {
        case 1: return local;
        case 2: return la;
        case 3: return f * other;
        case 4: return f * other + local;
        case 5: return f * other + la;
        case 6: return f * (other - local);
        case 7: return f * (other - local) + local;
        case 8: return f * (other - local) + la;
        case 9: return (1 - f) * local + 0;
        default: return 0;
    }
}

// Colour and alpha before the fog; false: not drawn. `cover`: how much of the pixel a cut-out fills.
float4 ps_main(P p) : SV_Target {
    float4 t = 1;
    if (more.w) {
        float2 uv = p.uv.xy;
        if (size.z > 0) {
            // whole dots, with an edge one screen pixel wide
            float2 at = uv * size.xy, d = max(fwidth(at), 1e-4), c = floor(at - 0.5) + 0.5;
            uv = (c + saturate((at - c - 0.5) / d + 0.5)) / size.xy;
            t = tex.SampleLevel(clamp_at, uv, 0);
            if (t.a > 0) t.rgb /= t.a;
        } else {
            t = size.w > 0 ? tex.Sample(near_at, uv) : tex.Sample(wrap_at, uv);
            if (t.a > 0) t.rgb /= t.a;
        }
    }
    float4 it = saturate(p.colour);
    // a texture's holes (its alpha is 0 or 1): edges at half cover, smoothed by the samples
    float ta = t.a, cover = 1;
    bool cut = size.z == 0 && more.w && constant.a > 0.99 && alpha_mode.x == 3;
    if (cut && (alpha_mode.x == 3 && alpha_mode.w == 1)) { cover = saturate((ta - 0.5) / max(fwidth(ta), 0.02) + 0.5); if (cover <= 0) discard; ta = 1; }
    float la = alpha_mode.z == 0 ? it.a : constant.a, oa = alpha_mode.w == 0 ? it.a : alpha_mode.w == 1 ? ta : constant.a;
    float a = saturate(combine3(alpha_mode, la, oa, la, oa, ta).x);
    float3 local = colour_mode.z == 0 ? it.rgb : constant.rgb;
    float3 other = colour_mode.w == 0 ? it.rgb : colour_mode.w == 1 ? t.rgb : constant.rgb;
    float3 c = saturate(combine3(colour_mode, local, other, la, oa, ta));
    float r = more.y;
    float v = round(a * 255);
    bool ok = true;
    switch (more.x) {
        case 0: ok = false; break;
        case 1: ok = v < r; break;
        case 2: ok = v == r; break;
        case 3: ok = v <= r; break;
        case 4: ok = v > r; break;
        case 5: ok = v != r; break;
        case 6: ok = v >= r; break;
    }
    if (!ok) discard;
    if (more.z) c = lerp(c, fog_colour.rgb, fog_at(p.uv.z));
    return float4(c, cut ? cover : a);
}

// The same for a texture without holes, drawn with full cover: no pixel is left out.
float4 ps_solid(P p) : SV_Target {
    float3 t = size.w > 0 ? tex.Sample(near_at, p.uv.xy).rgb : tex.Sample(wrap_at, p.uv.xy).rgb;
    float4 it = saturate(p.colour);
    float la = alpha_mode.z == 0 ? it.a : constant.a;
    float3 local = colour_mode.z == 0 ? it.rgb : constant.rgb;
    float3 other = colour_mode.w == 0 ? it.rgb : colour_mode.w == 1 ? t : constant.rgb;
    float3 c = saturate(combine3(colour_mode, local, other, la, 1, 1));
    if (more.z) c = lerp(c, fog_colour.rgb, fog_at(p.uv.z));
    return float4(c, 1);
}

// A finished buffer onto the screen (uv.z: 1 = square pixels).
// constant.x: the card's gamma.
float4 ps_copy(P p) : SV_Target {
    float3 c = p.uv.z > 0 ? tex.SampleLevel(near_at, p.uv.xy, 0).rgb : tex.SampleLevel(clamp_at, p.uv.xy, 0).rgb;
    return float4(pow(c, 1 / constant.x), 1);
}

// Our own pictures (the menu) over it.
float4 ps_over(P p) : SV_Target { return tex.SampleLevel(near_at, p.uv.xy, 0); }
