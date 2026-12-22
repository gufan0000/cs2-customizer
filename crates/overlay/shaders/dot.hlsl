// 火花、毒滴、冰晶：一次提交全部粒子，每个一个小方块。只加光，不压原画面。
cbuffer C : register(b0) { float2 res; };
struct In {
    float4 seg : SEG;     // 头、尾，像素
    float4 color : COLOR; // rgb 和浓淡
    float2 shape : SHAPE; // 半径、形状（0 光条，1 冰晶）
    uint id : SV_VertexID;
};
struct V {
    float4 pos : SV_Position;
    float2 q : Q;
    nointerpolation float3 s : S; // 长度、半径、形状
    nointerpolation float4 color : COLOR;
};

V vs(In i) {
    float2 a = i.seg.xy, b = i.seg.zw, d = a - b;
    float len = length(d), r = i.shape.x, pad = r + 1.5;
    float2 x = len > .001 ? d / len : float2(1, 0), y = float2(-x.y, x.x);
    float2 c = float2(i.id & 1, i.id >> 1);
    float2 q = float2(lerp(-pad, len + pad, c.x), lerp(-pad, pad, c.y));
    float2 px = b + x * q.x + y * q.y;
    V o;
    o.pos = float4(px.x / res.x * 2 - 1, 1 - px.y / res.y * 2, 0, 1);
    o.q = q;
    o.s = float3(len, r, i.shape.y);
    o.color = i.color;
    return o;
}
float4 ps(V v) : SV_Target {
    float d;
    if (v.s.z > .5) {
        // 尖角朝运动方向的菱形，长边是尾巴到头
        float2 q = float2(v.q.x - v.s.x * .5, v.q.y), hs = float2(v.s.x * .5 + .01, v.s.y);
        d = (abs(q.x) / hs.x + abs(q.y) / hs.y - 1) * v.s.y * .8;
    } else {
        d = length(float2(v.q.x - clamp(v.q.x, 0, v.s.x), v.q.y)) - v.s.y;
    }
    float a = saturate(.5 - d) * v.color.a;
    // 光条从尾到头变亮
    if (v.s.z < .5 && v.s.x > 1) a *= saturate(.15 + v.q.x / v.s.x);
    return float4(v.color.rgb * a, 0);
}
