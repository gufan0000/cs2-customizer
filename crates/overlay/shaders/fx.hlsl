// 8 套边缘特效和闪光遮罩，一次画完整屏。输出是预乘透明度：rgb 是加上去的光，a 是压掉多少原画面。
// 和设置界面里的预览（apps/ui/src/fx.ts）是同一套公式，改一边要改另一边。
cbuffer C : register(b0) {
    float2 res; float t; float edge;
    float3 ca; float w;
    float3 cb; float flash;
    float3 fc; float fstyle;
    int mode; float3 pad;
    float4 shock[4]; // xy 中心，z 过了多久，w 强度
};

float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 v = float2((id << 1) & 2, id & 2);
    return float4(v.x * 2 - 1, 1 - v.y * 2, 0, 1); // 顺时针，不然会当成背面剔掉
}

float md(float x, float p) { return x - p * floor(x / p); }
float h1(float n) { return frac(sin(n * 127.1) * 43758.5453); }
float2 h2(float2 p) { return frac(sin(float2(dot(p, float2(127.1, 311.7)), dot(p, float2(269.5, 183.3)))) * 43758.5453); }
float ns(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(h2(i).x, h2(i + float2(1, 0)).x, f.x), lerp(h2(i + float2(0, 1)).x, h2(i + 1).x, f.x), f.y);
}
// 横向每 P 格接回开头，绕屏幕一圈不留接缝
float nx(float2 p, float P) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    float a = md(i.x, P), b = md(i.x + 1, P);
    return lerp(lerp(h2(float2(a, i.y)).x, h2(float2(b, i.y)).x, f.x), lerp(h2(float2(a, i.y + 1)).x, h2(float2(b, i.y + 1)).x, f.x), f.y);
}
float fbm(float2 p) {
    float s = 0, a = .5;
    [unroll] for (int i = 0; i < 5; i++) {
        s += a * ns(p);
        p = float2(1.6 * p.x - 1.2 * p.y, 1.2 * p.x + 1.6 * p.y);
        a *= .5;
    }
    return s;
}
float2 vor(float2 p) {
    float2 n = floor(p), f = frac(p);
    float a = 9, b = 9;
    [unroll] for (int j = -1; j < 2; j++)
        [unroll] for (int i = -1; i < 2; i++) {
            float2 g = float2(i, j);
            float d = length(g + h2(n + g) - f);
            if (d < a) { b = a; a = d; } else if (d < b) b = d;
        }
    return float2(a, b - a);
}
// 毒雾里往上冒的泡
float bub(float2 p) {
    float2 q = p * 24 + float2(0, -t * .9), id = floor(q), o = h2(id);
    return step(.6, o.x) * smoothstep(.05 + .2 * o.y, 0, length(frac(q) - .5 - (o - .5) * .4));
}
float3 hue(float h) { return saturate(abs(frac(h + float3(0, 2. / 3, 1. / 3)) * 6 - 3) - 1); }

float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 uv = float2(pos.x / res.x, 1 - pos.y / res.y);
    float ar = res.x / res.y;
    float2 p = (uv - .5) * float2(ar, 1);
    float ring = 0;
    [unroll] for (int i = 0; i < 4; i++) {
        float4 s = shock[i];
        float r = length(p - s.xy), R = s.z * 1.75;
        float q = (r - R) * (11 - s.z * 5);
        ring += exp(-q * q) * s.w * exp(-s.z * 2.8);
    }

    // 准心周围压暗，别挡着看人（预览里没有这一句）
    ring *= .15 + .85 * smoothstep(.08, .45, length(p));

    float2 e2 = .5 * float2(ar, 1) - abs(p);
    float k = .07, hh = saturate(.5 + .5 * (e2.y - e2.x) / k);
    float e = lerp(e2.y, e2.x, hh) - k * hh * (1 - hh);
    float E = edge, m = 0, h = 0, an = atan2(p.y, p.x) / 6.2831853;
    float reach = mode == 2 || mode == 3 ? 4 : 3.2;
    // 屏幕中间这一大片什么都没有，早点跳过，省显卡
    [branch] if (E > .002 && e < w * reach) {
        [branch] switch (mode) {
        case 0: {
            float x = pow(nx(float2(an * 163, length(p) * 2.6 - t * 7), 163), 5) * 4 + pow(nx(float2(an * 441, length(p) * 5 - t * 11), 441), 8) * 9;
            m = pow(smoothstep(w * 1.4, 0, e), 1.8) * .62 + x * smoothstep(w * 2.6, 0, e) * .5;
            h = min(x, 1.6) * smoothstep(w * 1.9, 0, e) * .36;
            break;
        }
        case 1: {
            float2 f = p * 4.2 + normalize(p + 1e-4) * t * -.2;
            float n = fbm(f * 1.5 + float2(0, -t * 2.6)), n2 = fbm(f * 3 + n * 2 + float2(0, -t * 3.4));
            float v = (w * 1.55 * E - e) / (w * 1.5) + (n2 - .5) * 1.9;
            m = smoothstep(0, .75, v);
            h = smoothstep(.62, 1.35, v);
            break;
        }
        case 2: {
            [unroll] for (int i = 0; i < 4; i++) {
                float fi = i, tt = floor(t * 22 + fi * 3) * .37;
                float j = (fbm(float2(cos(an * 6.2831853) * 4 + fi * 9, sin(an * 6.2831853) * 4 + tt * 3)) - .5) * w * 2.6 + (nx(float2(an * 239, tt * 7 + fi), 239) - .5) * w * .55;
                float d = abs(e - w * (.35 + .32 * fi) - j), g = step(.35, h1(tt + fi));
                m += g * .0045 / (d + .0022);
                h += g * .0016 / (d + .0011);
            }
            float fade = smoothstep(w * 4, w * 2.6, e);
            m = min(m, 1.6) * fade;
            h = min(h, 1.3) * fade;
            m += pow(smoothstep(w * 1.6, 0, e), 2) * .5;
            break;
        }
        case 3: {
            float x = e / w - t * 1.5, l = pow(.5 + .5 * cos(x * 6.283 * 1.15), 26), f = smoothstep(w * 3.6, w * .1, e);
            m = l * f * 1.3 + pow(smoothstep(w, 0, e), 2) * .6;
            h = pow(.5 + .5 * cos((x + .12) * 6.283 * 1.15), 40) * f * .9;
            break;
        }
        case 4: {
            float n = fbm(p * 3.4 + float2(t * .22, -t * .3)), n2 = fbm(p * 6 + n * 3 - t * .3);
            float v = (w * 1.4 * E - e) / (w * 1.5) + (n2 - .48) * 1.5;
            m = smoothstep(.08, .3, v) * (.34 + .5 * n2);
            h = smoothstep(.05, .15, v) * smoothstep(.34, .16, v) * 1.1 + bub(p) * smoothstep(.2, .6, v) * .9;
            break;
        }
        case 5: {
            float2 v = vor(p * 7 + fbm(p * 3) * 1.2);
            float cr = smoothstep(.11, 0, v.y), f = smoothstep(w * 3 * (.4 + E * .6), 0, e + (fbm(p * 5) - .5) * w) * smoothstep(w * reach, w * 2.4, e);
            m = cr * f * 1.3 + f * f * .42;
            h = smoothstep(.045, 0, v.y) * f * (.6 + .5 * sin(t * 9 + v.x * 9));
            break;
        }
        case 6: {
            float2 v = vor(p * 9 + fbm(p * 4) * .6), v2 = vor(p * 24);
            float f = smoothstep(0, 1, (w * 2.6 * E - e + (v.x - .5) * w * 1.5) / (w * 1.6)) * smoothstep(w * reach, w * 2.4, e);
            m = f * (.3 + .5 * v2.x + .25 * v.x);
            h = f * (smoothstep(.07, 0, v.y) * .75 + smoothstep(.05, 0, v2.y) * .3);
            break;
        }
        default:
            m = pow(smoothstep(w * 1.3, 0, e), 2.2) * .75;
            h = pow(smoothstep(w * .3, 0, e), 2) * .6;
            break;
        }
    }
    m *= min(E, 1.5);
    h *= min(E, 1.5);
    float3 g = ca * m + cb * h * 1.15;
    float4 o;
    if (mode == 6) {
        float q = min(m * .85, .92);
        o = float4(g * q + cb * h * .45, q);
    } else
        o = float4(g, min(m * .55, .75));
    o.rgb += (ca * .55 + cb * .45) * ring * (.2 + .35 * E);

    [branch] if (flash > .002) {
        float r = length(p), f = flash;
        float3 c = fc;
        int s = (int)fstyle;
        if (s == 1) f *= lerp(.45, 1.1, smoothstep(.05, .75, r)); // 柔和：中间透一点，看得见前面
        else if (s == 2) c = lerp(fc, hue(t * .22 + an + r * .3), .75);
        else if (s == 3) {
            float x = frac(r * 2.2 - t * .8);
            c = lerp(fc, 1, .55 * pow(x, 6) * smoothstep(1.1, .1, r));
        } else if (s == 4) f *= .82 + .18 * sin(t * 15); // 每秒不到 3 次，免得引发光敏反应
        else if (s == 5) c = lerp(fc, 1, .5 * pow(.5 + .5 * cos((an * 12 + t * .5) * 6.2831853), 6) * smoothstep(0, .25, r) * smoothstep(1, .3, r));
        else if (s == 6) {
            float2 cell = p * 26 + float2(0, -t * 2), id = floor(cell), o2 = h2(id);
            c = lerp(fc, 1, smoothstep(.16 * o2.x + .04, 0, length(frac(cell) - .25 - o2 * .5)) * (.5 + .5 * sin(t * 5 + o2.y * 40)));
        }
        else if (s == 7) f *= .8 + .2 * sin(t * 5); // 一明一暗，慢慢地
        else if (s == 8) f *= lerp(1.15, .3, smoothstep(.02, .8, r)); // 中间最亮，往外散
        f = saturate(f);
        o.rgb = o.rgb * (1 - f) + c * f;
        o.a = o.a * (1 - f) + f;
    }
    // 渐变里加一点点噪声，不出现一圈圈的色带
    float dither = (h2(pos.xy + frac(t)).x - .5) * .012 * saturate((o.r + o.g + o.b + o.a) * 4);
    o.rgb = max(o.rgb + dither, 0);
    o.a = saturate(o.a);
    return o;
}
