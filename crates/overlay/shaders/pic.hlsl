// 贴一张图（击杀图标的一帧、闪光图片）。贴图已经是预乘透明度
cbuffer C : register(b0) {
    float4 dst; // 左、上、右、下，0～1
    float4 src;
    float alpha; float glow; float2 pad;
};
Texture2D tex : register(t0);
SamplerState smp : register(s0);
struct V { float4 pos : SV_Position; float2 uv : UV; };

V vs(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1), p = lerp(dst.xy, dst.zw, c);
    V o;
    o.pos = float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
    o.uv = lerp(src.xy, src.zw, c);
    return o;
}
float4 ps(V v) : SV_Target {
    float4 c = tex.Sample(smp, v.uv) * alpha;
    return float4(c.rgb * (1 + glow), c.a);
}
