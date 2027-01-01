// The glass, the capsule and the drops. Lengths are "drawing units": 1.15 of them are one px at 100 %. All colours are sRGB values and
// blended as such. The alpha of a picture says how much of the live screen is still seen there: 1 where nothing of ours is, 0 under
// opaque glass.

struct Shape {
    float4 box;    // left, top, width, height
    float4 form;   // corner, width of the bent edge, how far it bends, blur (level of the small pictures)
    float4 tint;
    float4 glow;   // the light a capsule throws on its sheet
    float4 cast;   // shadow: right, down, soft, strength
    float4 more;   // place of the light (capsule) or how wet it is (drop), opacity, strength of the rim, grain or depth of a press
    float4 root;   // drop: where it hangs, corner of the plate it leaves (0: no drop), direction
    float4 wave;   // drop: three swings of its skin, thickness of the neck in the middle
    float4 bead;   // drop: the bubble that tears off, thickness of the neck at its ends
    float4 off;    // drop: the plate it leaves
    float4 dyed;   // how much of it is water, how much is seen through it, share of the live picture, 1 for a plate
    float4 lens;   // capsule: from where the words grow, where the right end begins, from where that grows, how much
    float4 oil;    // capsule: three waves of the line and its height
    float4 tap;    // capsule: the swell of a press: place, radius, strength
};

cbuffer Frame : register(b0) {
    float2 uSize; float uPx; int uCount;           // the canvas in px, px in a unit
    float2 uOrigin; float uLight; float uDim;      // of the canvas in the window
    float4 uOn;                                    // the sheet the capsule lies on
    float uOnCorner; int uLives; float2 uInk;      // px of the canvas to the picture of the words
    float4 uMean;                                  // the colour behind the menu
    float4 uSpan;                                  // the water: top, height, how it falls
    float4 uAbove, uBelow, uCap;                   // its colours; how much brighter it may get
    float4 uLive[12];                              // where the live picture lies under us, the panel first
    Shape uShapes[24];
};
cbuffer Words : register(b1) {
    float4 uPage;                                  // place in the picture of all words, lift, opacity
    float4 uText;                                  // texels in a px (made smaller: how much is the screen alone), 1: cut to the shape, one texel of the page, or of the picture made smaller
};

Texture2D t0 : register(t0);
Texture2D t1 : register(t1);
Texture2D t2 : register(t2);
Texture2D t3 : register(t3);
Texture2D t4 : register(t4);
Texture2D t5 : register(t5);
Texture2D t6 : register(t6);
Texture2D tBack : register(t7);
Texture2D tInk : register(t8);
SamplerState sLinear : register(s0);

static const float PI = 3.14159;
static const float PANEL_CORNER = 25.3, LIST_CORNER = 22;

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(float2(i & 1, i >> 1) * 4 - 1, 0, 1); }

float hash(float2 p) {
    float3 q = frac(float3(p.xyx) * .1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}
float band(float x, float at, float wide) { x = (x - at) / wide; return exp(-x * x); }
float spot(float a, float w) { float x = a / w; return max(0, 1 - x * x); }
float2 place(float4 f) { return (f.xy + uOrigin) / uPx; }
float covers(float d) { return saturate(.5 - d * uPx); }

// Distance to a rounded box, and the direction away from it.
float3 rbox(float2 p, float4 b, float r) {
    float2 h = b.zw * .5, q = p - b.xy - h, g = float2(q.x < 0 ? -1 : 1, q.y < 0 ? -1 : 1), w = abs(q) - h + r, m = max(w, 0);
    float l = length(m);
    if (l > 0) return float3(l - r, g * m / l);
    return w.x > w.y ? float3(w.x - r, g.x, 0) : float3(w.y - r, 0, g.y);
}
float melt(float a, float b, float k) { float h = max(k - abs(a - b), 0) / k; return min(a, b) - h * h * h * k / 6; }

// Distance to a drop: its swinging skin, the neck, the bubble.
float skin(float2 p, int i, float r) {
    float4 b = uShapes[i].box, w = uShapes[i].wave, k = uShapes[i].root, e = uShapes[i].bead;
    float2 c = b.xy + b.zw * .5, u = (p - c) / (b.zw * .5);
    float a = atan2(u.y, u.x + 1e-6) - k.w, inner = smoothstep(.05, .7, length(u));
    float d = rbox(p, b, r).x - inner * (w.x * cos(2 * a) + w.y * cos(3 * a) + w.z * cos(4 * a));
    if (e.w > .3) {
        float2 q = clamp(k.xy, b.xy + min(r, 12), b.xy + b.zw - min(r, 12)), l = q - k.xy;
        float t = saturate(dot(p - k.xy, l) / max(dot(l, l), 1)), v = 2 * t - 1;
        d = melt(d, length(p - k.xy - l * t) - lerp(w.w, e.w, v * v), 16);
    }
    if (e.z > .2) d = min(d, length(p - e.xy) - e.z);
    return d;
}
float3 form(float2 p, int i, float r) {
    float3 o = rbox(p, uShapes[i].box, r);
    [branch] if (uShapes[i].root.z > 0) {
        float2 e = float2(.8, 0);
        float2 n = float2(skin(p + e.xy, i, r) - skin(p - e.xy, i, r), skin(p + e.yx, i, r) - skin(p - e.yx, i, r));
        o = float3(skin(p, i, r), n / max(length(n), 1e-4));
    }
    return o;
}

// Half the size, softly. uText.r (x is a name in the macro): how much of it is the screen behind (t1), without what is drawn on it (t0).
float4 down(float4 f : SV_Position) : SV_Target {
    float2 u = f.xy * uText.zw, e = .5 * uText.zw;
#define D(x, y) lerp(t0.SampleLevel(sLinear, u + e * float2(x, y), 0).rgb, t1.SampleLevel(sLinear, u + e * float2(x, y), 0).rgb, uText.r)
    float3 c = D(0, 0) * .125 + (D(-2, -2) + D(2, -2) + D(-2, 2) + D(2, 2)) * .03125 + (D(0, -2) + D(0, 2) + D(-2, 0) + D(2, 0)) * .0625
        + (D(-1, -1) + D(1, -1) + D(-1, 1) + D(1, 1)) * .125;
    return float4(c, 1);
}

// What a layer of glass lies on: its shadow, and the light of a capsule.
float4 ground(float4 f : SV_Position) : SV_Target {
    float2 p = place(f);
    float4 src = t0.Load(int3(f.xy, 0));
    float3 c = src.rgb;
    float th = src.a;
    [loop] for (int i = 0; i < uCount; i++) {
        float4 b = uShapes[i].box, k = uShapes[i].cast, g = uShapes[i].glow, m = uShapes[i].more;
        float r = uShapes[i].form.x, R = min(r + k.z * .9, min(b.z, b.w) * .5), d = form(p - k.xy, i, R).x;
        float soft = smoothstep(k.z, -k.z, d + k.z * .35), ring = band(d + k.z * 1.1, 0, k.z * .8 + 1);
        float3 e = form(p, i, r);
        float over = smoothstep(1, -1, e.x), core = smoothstep(k.z * .8, -k.z * .8, form(p - k.xy * 1.25, i, R).x);
        float dark = 1 - k.w * m.y * (soft * (.54 + .46 * ring * (1 - over)) + over * core * .55);
        // Glass that has set shows no shadow of its own, as the live picture under it has none.
        dark = lerp(dark, 1, over * saturate((uShapes[i].dyed.x - .4) / .6));
        c *= dark;
        th *= dark;
        if (g.a > 0) {
            float3 lamp = lerp(uShapes[i].tint.rgb, 1, .3);
            float near = (p.x - b.x - b.z * m.x) / (b.z * .42), under = smoothstep(.05, .95, e.z), out_ = max(e.x, 0);
            float shine = (exp(-out_ / 3.2) * .62 + exp(-out_ / 9) * .34) * exp(min(e.x + 1, 0) / 2.2) * under * (.42 + .58 * exp(-near * near));
            float q = saturate(m.y * g.a * shine * (1 - .55 * m.w));
            c += (lamp - c) * q;
            th *= 1 - q;
        }
    }
    if (uOn.z > 0) {
        float m = smoothstep(.5, -1.5, rbox(p, uOn, uOnCorner).x);
        c = lerp(src.rgb, c, m);
        th = lerp(src.a, th, m);
    }
    return float4(c, th);
}

#define P(t, u) t.SampleLevel(sLinear, u, 0).rgb
float3 cubic(Texture2D t, float2 u) {
    float2 z;
    t.GetDimensions(z.x, z.y);
    float2 x = u * z - .5, f = frac(x);
    x -= f;
    float2 a = f * f, b = a * f, w0 = (1 - 3 * f + 3 * a - b) / 6, w1 = (4 - 6 * a + 3 * b) / 6, w3 = b / 6, w2 = 1 - w0 - w1 - w3, s0 = w0 + w1, s1 = w2 + w3;
    float2 p0 = (x - .5 + w1 / s0) / z, p1 = (x + 1.5 + w3 / s1) / z;
    return lerp(lerp(P(t, p1), P(t, float2(p0.x, p1.y)), s0.x), lerp(P(t, float2(p1.x, p0.y)), P(t, p0), s0.x), s0.y);
}
float3 level(int k, float2 u) {
    [branch] if (k <= 0) return P(t0, u);
    else if (k == 1) return cubic(t1, u);
    else if (k == 2) return cubic(t2, u);
    else if (k == 3) return cubic(t3, u);
    else if (k == 4) return cubic(t4, u);
    else if (k == 5) return cubic(t5, u);
    else return cubic(t6, u);
}
// The ground, blurred; mirrored at the edge of the canvas.
float3 see(float2 p, float lod) {
    float2 u = (p * uPx - uOrigin) / uSize;
    u = 1 - abs(1 - abs(u));
    lod = clamp(lod, 0, 6);
    int k = int(lod);
    float f = lod - float(k);
    float3 a = level(k, u);
    [branch] if (f >= .01) a = lerp(a, level(k + 1, u), f);
    return a;
}

// Two rows that go through the same arithmetic: the colour, and the colour without what shines through from the live picture.
typedef float2x3 Both;
Both both(float3 a) { return Both(a, a); }
Both dye(Both a, float3 b) { return Both(a[0] * b, a[1] * b); }
float leftover(Both v) { return saturate(dot(v[0] - v[1], 1. / 3)); }

float live(float2 p) {
    float l = 0;
    [loop] for (int i = 0; i < uLives; i++) l = max(l, covers(rbox(p, uLive[i], i > 0 ? LIST_CORNER : PANEL_CORNER).x));
    return l;
}
// The lamp in the rim: two windows of light above, one below.
float windows(float2 p, float4 b) {
    float2 h = (p - b.xy - b.zw * .5) / (b.zw * .5);
    float up = atan2(h.x, -h.y), dw = atan2(-h.x, h.y);
    return max(max(spot(up + .42 - uLight, .27), .75 * spot(up - .05 - uLight, .08)), .85 * spot(dw + .42 - uLight, .36));
}

float4 glass(float4 fc : SV_Position) : SV_Target {
    float2 p = place(fc), grit = fc.xy + uOrigin;
    float4 src = t0.Load(int3(fc.xy, 0));
    float3 c = src.rgb;
    float th = src.a;
    [loop] for (int i = 0; i < uCount; i++) {
        float4 b = uShapes[i].box, f = uShapes[i].form, tint = uShapes[i].tint, m = uShapes[i].more, dyed = uShapes[i].dyed;
        float3 e0 = form(p, i, f.x);
        float d = e0.x;
        float2 n = e0.yz;
        [branch] if (d <= 1) {
            float t = saturate(1 + d / f.y), bend = (1 - sqrt(max(0, 1 - t * t * .99))) * f.z;
            float z = hash(grit), z2 = hash(grit + 71.7);
            float2 q = p - n * bend + (float2(z, z2) - .5) * m.w * (1 - t) * 5;
            float lod = f.w - 2.2 * t * step(.01, f.z);
            float3 seen;
            [branch] if (bend > .4) {
                seen.r = see(q + n * bend * .09, lod).r;
                seen.g = see(q, lod).g;
                seen.b = see(q - n * bend * .09, lod).b;
            } else seen = see(q, lod);
            // The water is blue by itself.
            float deep = saturate((p.y - uSpan.x) / uSpan.y);
            float3 own = lerp(uBelow.rgb, uAbove.rgb, uSpan.z > 0 ? exp(-uSpan.z * deep) : 1 - deep);
            float3 water = clamp(own + (seen - uMean.rgb) * float3(.55, .9, 1.05) * dyed.y, own * .45, own + uCap.rgb);
            seen = lerp(lerp(seen, water, dyed.x), own, dyed.z);
            Both v = Both(seen, seen - (dyed.w > 0 ? src.a : dyed.z));
            v += (both(tint.rgb) - v) * tint.a;
            v += (z - .5) * m.w * .035;
            // The bevel catches light.
            float lip = smoothstep(-f.y, 0, d);
            v += (1 - v) * lip * lip * m.z * (.06 + .13 * max(0, -n.y) + .1 * max(0, n.y));
            float ln = band(d, -.85, 1.05 + .3 * m.z), win = (1 - uDim) * windows(p, b);
            v = dye(v, 1 - ln * m.z * lerp(float3(.17, .22, .21), float3(.13, .15, .14), max(0, -n.y)));
            float thick = 1.05 * win * win, hl = smoothstep(thick + .75, thick - .45, abs(d + 1.25) * 1.2) * min(1, win * 1.5);
            v += (1 - v) * saturate(hl * m.z * .97);
            v += (1 - v) * .16 * win * m.z * exp(d / (f.y * .55 + 1));
            v += (1 - v) * .13 * m.z * band(d, -2.5, 1.1) * max(0, -n.y);
            float held = uOn.z > 0 ? covers(rbox(p, uOn, uOnCorner).x) : 1;
            [branch] if (uShapes[i].root.z > 0) {
                float half_ = min(b.z, b.w) * .5;
                float2 mid = b.xy + b.zw * .5, to = (p - mid) / max(length(p - mid), 1), g = p - (mid + float2(-.46, -.52) * float2(b.z * .5, half_));
                g = float2(g.x * .86 - g.y * .5, g.x * .5 + g.y * .86) / (half_ * float2(.36, .15) + 1);
                v += (1 - v) * m.x * (.62 * exp(-pow(dot(g, g), 1.4)) + .55 * band(d, -half_ * .17, 1 + half_ * .025) * smoothstep(.72, .97, dot(to, float2(.62, .78))));
                float4 e = uShapes[i].bead;
                float q3 = e.z > .2 ? length(p - e.xy) / e.z : 9;
                if (q3 < 1.3) {
                    v = both(see(p + (p - e.xy) * .8, 0) * 1.06);
                    v += (1 - v) * (.42 * band(q3, .84, .2) + .75 * band(length(p - e.xy + e.z * .34), 0, e.z * .3));
                }
                held *= 1 - covers(rbox(p, uShapes[i].off, uShapes[i].root.z).x);
            }
            float cov = covers(d) * m.y * held;
            c = lerp(c, v[0], cov);
            th = lerp(th, leftover(v), cov);
        }
    }
    return float4(c, th);
}

// The lamp in the rims of everything that is at rest: apart from the glass, because it turns with the pointer.
float4 rims(float4 fc : SV_Position) : SV_Target {
    float2 p = place(fc);
    float white = 0;
    [loop] for (int i = 0; i < uCount; i++) {
        float4 b = uShapes[i].box, f = uShapes[i].form, m = uShapes[i].more;
        float d = form(p, i, f.x).x;
        if (d <= 1) {
            float win = windows(p, b), thick = 1.05 * win * win, on = covers(d) * m.y;
            float hl = smoothstep(thick + .75, thick - .45, abs(d + 1.25) * 1.2) * min(1, win * 1.5);
            float own = 1 - (1 - saturate(hl * m.z * .97)) * (1 - .16 * win * m.z * exp(d / (f.y * .55 + 1)));
            white = 1 - (1 - white * (1 - on * (1 - uShapes[i].dyed.w))) * (1 - own * on);
        }
    }
    float4 c = t0.Load(int3(fc.xy, 0));
    return float4(c.rgb + (1 - c.rgb) * white, c.a * (1 - white));
}

float4 words(float2 q) {
    float2 u = (q * uPx - uOrigin) * uInk;
    return any(u < 0) || any(u > 1) ? 0 : tInk.SampleLevel(sLinear, u, 0);
}

// The capsule, uShapes[0], from behind to the front.
float4 aqua(float4 fc : SV_Position) : SV_Target {
    float2 p = place(fc);
    float4 src = t0.Load(int3(fc.xy, 0));
    float3 c = src.rgb;
    float th = src.a;
    Shape s = uShapes[0];
    float4 b = s.box, l = s.lens, w = s.oil, g = s.glow, tap = s.tap;
    float h = b.w, k = h / 56, r = s.form.x, far = b.z * .5 - r;
    float2 mid = b.xy + b.zw * .5;
    float3 e = rbox(p, b, r);
    float d = e.x;
    float2 n = e.yz;
    if (d > 1) return src;
    float t = saturate(1 + d / (h * .5)), bend = 1 - sqrt(max(0, 1 - t * t * .985));
    float2 u = (p - b.xy) / b.zw;
    float press = s.more.w, lively = 1 - .42 * press;
    // The swell of a press.
    float2 off = p - tap.xy;
    float gone = length(off), broad = (9 + tap.z * .10) * k, ring = tap.w * band(gone, tap.z, broad), trough = tap.w * band(gone, tap.z - broad * 1.8, broad);
    // What is under it.
    float2 q = mid + (p - mid) * float2(.955, .72) + n * bend * s.form.z - off / max(gone, 1) * (ring - trough) * 6 * k, fringe = n * bend * s.form.z * .12;
    float3 seen;
    seen.r = see(q - fringe, s.form.w).r;
    seen.g = see(q, s.form.w).g;
    seen.b = see(q + fringe, s.form.w).b;
    Both v = Both(seen, seen - src.a * live(p));
    // The line of the oil, an ellipse seen a little from above.
    float wide = b.z * .5 - 2.5 * k - (r - sqrt(max(0, r * r - pow(h * .2, 2)))), x = (p.x - mid.x) / wide, ell = sqrt(max(0, 1 - x * x));
    float climb = 2.6 * k * exp(-(1 - min(abs(x), 1)) * wide / (7 * k)), X = clamp(x, -1, 1) * PI, wave = w.x * sin(X * .5) + w.y * cos(X) + w.z * sin(X * 1.5);
    float swell = tap.w * 3.2 * k * (band(abs(p.x - tap.x), tap.z, broad * 1.5) - .5 * band(abs(p.x - tap.x), tap.z - broad * 2.4, broad * 1.5));
    float rest = -h * (.030 + .062 * smoothstep(1.5, 4.5, b.z / h)) * sin(X * .9);
    float ln = b.y + h * .565 + rest + w.w - climb - swell, near = ln + wave + ell * h * .058, back = ln - rest * .35 + wave * .72 - ell * h * .058;
    float under = smoothstep(-1.3 * k, 1.3 * k, p.y - near), top = smoothstep(-k, k, p.y - back) * (1 - under), deep = saturate((p.y - near) / max(1, b.y + h - near));
    // Words and icon behind the tank, larger.
    float mine = covers(d), grow = l.w * (1 - .15 * pow(t, 3)), dip = smoothstep(-1.5 * k, 1.5 * k, p.y - near);
    float2 from = float2(p.x < l.y ? l.x : l.z, mid.y);
    float2 at = from + (p - from) / float2(l.w, grow) + n * bend * 6 * k - float2(.9 * k * (dip - .5), .7 * k * band(p.y, near, 3.2 * k)) - off / max(gone, 1) * (ring - trough) * 2.2 * k;
    float4 ink = words(at) * mine, red = words(at - n * bend * 1.6 * k) * mine, blue = words(at + n * bend * 1.6 * k) * mine;
    v *= 1 - .70 * under;
    v = dye(v, 1 - float3(red.a, ink.a, blue.a)) + both(float3(red.r, ink.g, blue.b));
    c = c * (1 - ink.a) + ink.rgb;
    th *= 1 - ink.a;
    // The liquid.
    float lx = lerp(mid.x - far, mid.x + far, s.more.x), spread = (26 + 58 * saturate(u.y)) * k * lerp(.45, 1, smoothstep(20, 120, far));
    float beam = band(p.x, lx, spread), pool = band(p.x, lx, spread * 1.9);
    float below = .80 + .38 * pool + .22 * beam + .12 * deep, glowing = g.a * lerp(.22 * top, below, under);
    float3 lamp = s.tint.rgb, pure = lerp(lamp / max(max(lamp.r, lamp.g), max(lamp.b, .001)), 1, .22);
    float dense = smoothstep(.56, .98, deep), grey = min(min(lamp.r, lamp.g), lamp.b) * .7, most = max(max(lamp.r, lamp.g), lamp.b);
    float3 hue = (lamp - grey) * most / max(.001, most - grey);
    hue *= pow(min(1, .145 / max(.001, dot(pow(abs(hue), 2.2), float3(.2126, .7152, .0722)))), .4545);
    v = dye(v, lerp(1, lerp(pure, 1, .80) * lerp(1, .6, dense), min(glowing, 1))) + both(hue * g.a * max(under, .22 * top) * lerp(.86, 1.30, dense) * (.82 + .24 * pool + .10 * beam));
    v *= 1 - press * .42 * exp(-max(0, p.y - b.y) / (9 * k));
    // The lip where oil and liquid meet.
    v += (both(lerp(lamp, 1, .62)) - v) * (band(p.y, near - .3 * k, 1.5 * k) * .46 + band(p.y, back, 1.3 * k) * .24) * smoothstep(1.01, .90, abs(x)) * (.55 + .45 * pool);
    v *= 1 - .13 * band(p.y, near + 3.4 * k, 2.2 * k) * smoothstep(1, .9, abs(x));
    v += dye(1 - v, max(0, ring) * .09 * lerp(1, lamp, .35));
    v *= 1 - trough * .08;
    float2 gloss = (p - float2(mid.x, b.y + h * .02)) / float2(b.z * .52, h * .47);
    v += (1 - v) * .025 * smoothstep(1, .82, length(gloss)) * smoothstep(0, -.16, u.y - .46) * lerp(1, .45, saturate(u.y / .46)) * lively;
    // The wall.
    float3 lit = lerp(1, lamp, .62 * smoothstep(-2 * k, 7 * k, p.y - near) * g.a);
    v *= 1 - band(d, -.6, 1.05) * .24;
    v += (both(lit) - v) * band(d, -2.8 * k - .3, 1.2 * k + .2) * (.34 + .34 * abs(n.y));
    v *= 1 - band(d, -5.3 * k, 1.3 * k) * .12;
    float hold = smoothstep(-.93 * r, -.6 * r, d), left = smoothstep(.12, .55, -n.x) * smoothstep(-.93, -.55, n.y), right = smoothstep(.10, .5, n.x);
    v += (1 - v) * lively * hold * left * (band(d, -6.8 * k, 1.7 * k) * smoothstep(.66, .05, n.y) * .95 + band(d, -11.6 * k, 1.15 * k) * smoothstep(.32, -.25, n.y) * .78);
    v += (1 - v) * hold * right * smoothstep(-.86, -.45, n.y) * smoothstep(.72, .1, n.y) * smoothstep(-15 * k, -13 * k, d) * smoothstep(-4.8 * k, -6.6 * k, d) * .26;
    v += (1 - v) * hold * right * band(d, -6.2 * k, k) * smoothstep(-.2, .35, n.y) * smoothstep(.95, .6, n.y) * .62;
    v += (1 - v) * band(d, -1.8, 1.1) * max(0, -n.y) * smoothstep(.02, .22, u.x) * smoothstep(.70, .34, u.x) * .9 * lively;
    v += (both(lerp(1, lamp, .35)) - v) * band(d, -3.7 * k, 2.3 * k) * max(0, n.y) * (.16 + .70 * band(p.x, lx, spread * 1.1));
    float cov = mine * s.more.y;
    return float4(lerp(c, v[0], cov), lerp(th, leftover(v), cov));
}

// What the window shows: our picture less the screen under it. uShapes[0]: the capsule, then the lists that lie over it.
float4 last(float4 fc : SV_Position) : SV_Target {
    float2 p = place(fc);
    float4 c = t0.Load(int3(fc.xy, 0));
    float3 back = lerp(tBack.Load(int3(fc.xy, 0)).rgb, min(uAbove.rgb, uBelow.rgb), live(p));
    float cut = uShapes[0].more.y > 0 ? covers(rbox(p, uShapes[0].box, uShapes[0].form.x).x) : 0;
    [loop] for (int i = 1; i < uCount; i++) cut *= 1 - covers(form(p, i, uShapes[i].form.x).x);
    float4 a = words(p) * (1 - cut);
    c.rgb = c.rgb * (1 - a.a) + a.rgb;
    c.a *= 1 - a.a;
    float A = 1 - c.a, noise = (frac(52.9829189 * frac(dot(fc.xy + uOrigin, float2(.06711056, .00583715)))) - .5) / 255;
    return float4(clamp(c.rgb - back * c.a + (A > .01 ? noise : 0), 0, A), A);
}

// The picture of all words. A list takes the words under it away and puts its own there.
float inside(float2 texel) { return uText.y > 0 ? covers(form((texel / uText.x + uOrigin) / uPx, 0, uShapes[0].form.x).x) : 1; }
float4 wipe(float4 f : SV_Position) : SV_Target { return inside(f.xy); }
float4 word(float4 f : SV_Position) : SV_Target {
    return t0.SampleLevel(sLinear, (f.xy - uPage.xy - float2(0, uPage.z)) * uText.zw, 0) * uPage.w * inside(f.xy);
}
