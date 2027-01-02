//! Every shader in the game, embedded as GLSL ES 1.00 source strings so that
//! no shader files are needed at runtime.

pub const WORLD_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

uniform mat4 Projection;
uniform mat4 Model;
uniform float u_time;

varying vec3 v_world;
varying vec3 v_normal;
varying vec3 v_albedo;
varying vec2 v_uv;
varying float v_mat;

void main() {
    vec4 wp = Model * vec4(position, 1.0);
    // Gentle foliage motion leaves the cached shadow geometry stable.
    if (normal.w > 0.5 && normal.w < 1.5) {
        float gust = sin(u_time * 0.72 + wp.x * 0.12 + wp.z * 0.09);
        wp.x += 0.045 * gust * clamp(wp.y * 0.08 + 0.35, 0.0, 1.0);
    }
    v_world = wp.xyz;
    v_normal = normal.xyz;
    v_mat = normal.w;
    v_albedo = color0.rgb / 255.0;
    v_uv = texcoord;
    gl_Position = Projection * wp;
}
"#;

pub const WORLD_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec3 v_world;
varying vec3 v_normal;
varying vec3 v_albedo;
varying vec2 v_uv;
varying float v_mat;

uniform vec3 u_cam_pos;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_col;
uniform vec3 u_sky_amb;
uniform vec3 u_ground_amb;
uniform vec3 u_fog_cool;
uniform vec3 u_fog_warm;
uniform float u_fog_density;
uniform float u_fog_falloff;
uniform float u_time;
uniform float u_exposure;
uniform float u_night;
uniform mat4 u_light_vp;
uniform vec2 u_shadow_texel;
uniform float u_shadow_strength;
uniform sampler2D u_shadow_map;
uniform sampler2D u_reflection;
uniform mat4 u_reflect_vp;
uniform float u_reflect_enabled;
uniform vec3 u_warm_pos;
uniform vec3 u_warm_col;
uniform vec3 u_fire_pos;
uniform float u_fire_power;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm3(vec2 p) {
    float s = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        s += a * vnoise(p);
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return s;
}

float unpack_depth(vec4 c) {
    return dot(c, vec4(1.0, 1.0 / 255.0, 1.0 / 65025.0, 1.0 / 16581375.0));
}

float shadow_factor(vec3 wp, vec3 n, vec3 l) {
    float ndl = clamp(dot(n, l), 0.0, 1.0);
    // Normal-offset receiver bias: push the lookup off the surface so grazing
    // snow never shadows itself.
    vec3 p = wp + n * (0.05 + 0.12 * (1.0 - ndl));
    vec4 lp = u_light_vp * vec4(p, 1.0);
    vec3 proj = lp.xyz / lp.w * 0.5 + 0.5;
    if (proj.x < 0.006 || proj.x > 0.994 || proj.y < 0.006 || proj.y > 0.994 || proj.z > 0.998) {
        return 1.0;
    }
    float bias = 0.00055 + 0.00095 * (1.0 - ndl);
    // 12-tap Vogel disk, rotated per pixel with interleaved gradient noise.
    // The packed depth map is nearest-filtered, so a wide rotated disk turns the
    // hard texel staircase into a soft penumbra, and the rotation breaks any
    // banding into fine grain that the post pass cleans up.
    float ang = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) * 6.2831853;
    float ca = cos(ang);
    float sa = sin(ang);
    float lit = 0.0;
    for (int i = 0; i < 12; i++) {
        float fi = float(i) + 0.5;
        float r = sqrt(fi * (1.0 / 12.0)) * 2.7;
        float a = fi * 2.39996323;
        vec2 o = vec2(cos(a), sin(a)) * r;
        o = vec2(ca * o.x - sa * o.y, sa * o.x + ca * o.y) * u_shadow_texel;
        float d = unpack_depth(texture2D(u_shadow_map, proj.xy + o));
        lit += step(proj.z - bias, d);
    }
    return mix(1.0, lit * (1.0 / 12.0), u_shadow_strength);
}

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

vec3 tonemap(vec3 c) {
    c = aces(c * u_exposure);
    return pow(c, vec3(1.0 / 2.2));
}

vec3 sky_gradient(vec3 d, vec3 sunDir) {
    float h = clamp(d.y, 0.0, 1.0);
    float sd = max(dot(d, sunDir), 0.0);
    if (u_night > 0.5) {
        float az = dot(normalize(d.xz + vec2(0.00001, 0.0)), normalize(sunDir.xz + vec2(0.00001, 0.0)));
        vec3 nzen = vec3(0.006, 0.012, 0.040);
        vec3 nmid = vec3(0.018, 0.040, 0.105);
        vec3 nhor = mix(vec3(0.045, 0.080, 0.170), vec3(0.16, 0.23, 0.42), pow(max(az, 0.0) * 0.5 + 0.5, 3.0));
        vec3 nc = mix(nmid, nzen, smoothstep(0.10, 0.72, h));
        nc = mix(nc, nhor, pow(1.0 - h, 4.5));
        nc += vec3(0.45, 0.58, 0.90) * pow(sd, 10.0) * 0.14;
        return nc;
    }
    vec3 zen = vec3(0.032, 0.090, 0.29);
    vec3 mid = vec3(0.115, 0.26, 0.57);
    vec3 horWarm = vec3(1.15, 0.55, 0.21);
    vec3 horCool = vec3(0.46, 0.40, 0.56);
    vec3 hor = mix(horCool, horWarm, pow(sd, 2.4));
    vec3 c = mix(mid, zen, smoothstep(0.10, 0.72, h));
    c = mix(c, hor, pow(1.0 - h, 4.5));
    c += vec3(1.0, 0.52, 0.22) * pow(sd, 10.0) * 0.32;
    return c;
}

vec3 apply_fog(vec3 col, vec3 wp) {
    vec3 d = wp - u_cam_pos;
    float dist = length(d);
    vec3 dir = d / max(dist, 0.0001);
    float b = u_fog_falloff;
    float camH = clamp(u_cam_pos.y, 0.0, 1000.0);
    float k = b * dir.y * dist;
    float integ;
    if (abs(k) < 0.0005) {
        integ = dist;
    } else {
        integ = dist * (1.0 - exp(-k)) / k;
    }
    float optical = u_fog_density * exp(-b * camH) * integ;
    float fogAmt = 1.0 - exp(-optical);
    float sunAmt = pow(max(dot(dir, u_sun_dir), 0.0), 6.0);
    vec3 fogCol = mix(u_fog_cool, u_fog_warm, sunAmt);
    return mix(col, fogCol, clamp(fogAmt, 0.0, 0.95));
}

void main() {
    vec3 N = normalize(v_normal);
    vec3 V = normalize(u_cam_pos - v_world);
    vec3 L = u_sun_dir;
    vec3 albedo = v_albedo;
    float snowMask = clamp(v_uv.x, 0.0, 1.0);
    float ao = clamp(v_uv.y, 0.0, 1.0);
    float mat = v_mat;
    float ndl = dot(N, L);
    vec3 col;

    if (mat > 4.5) {
        float flick = 0.93 + 0.07 * sin(u_time * 6.7 + v_world.x * 1.9) * sin(u_time * 2.9 + v_world.z * 0.7 + 1.3);
        if (mat < 5.25) {
            // Cabin panes: fire-warm heart low in the glass, dimmer at the sill and head.
            float px = v_uv.x;
            float py = v_uv.y;
            float rr = length(vec2((px - 0.5) * 1.05, (py - 0.36) * 1.25));
            float heart = 1.0 - smoothstep(0.08, 0.78, rr);
            float glow = 0.60 + 0.62 * heart;
            col = albedo * mix(2.2, 4.6, u_night) * glow * flick;
        } else if (mat > 5.25 && mat < 5.45) {
            // Campfire flames and embers: every vertex already carries the
            // orange-to-gold gradient, so a modest gain keeps the colour
            // saturated through the tone mapper and lets bloom carry the halo.
            col = albedo * mix(1.0, 1.70, u_night) * flick;
        } else if (mat < 5.75) {
            // Lantern pane and eave icicles: steady emissive.
            col = albedo * mix(2.3, 4.8, u_night) * flick;
        } else {
            // Animal eyeshine: dark glass by day, bright pinpoints in the dark.
            col = albedo * mix(0.35, 5.5, u_night);
        }
    } else if (mat > 3.5) {
        // ---------------- FROZEN LAKE AND FEN POOL ICE ----------------
        // uv.x = 0 for the lake sheet (with its wind-blown snow bank around the
        // old ellipse), uv.x = 1 for fen pool ice, which keeps only the light
        // patchy snow cover.
        vec2 wp = v_world.xz;
        float n1 = fbm3(wp * 0.30 + vec2(3.2, 8.1));
        float n2 = vnoise(wp * 1.9 + vec2(1.3, 7.7));
        float le = length(vec2((wp.x + 22.0) / 18.0, (wp.y + 42.0) / 12.5));
        le = mix(le, -9.0, step(0.5, v_uv.x));
        float cover = smoothstep(0.86, 1.12, n1 * 1.2 + n2 * 0.24 + 0.10 * vnoise(wp * 0.8 + 5.0));
        cover = max(cover, smoothstep(0.74, 0.96, le + 0.16 * (n2 - 0.35)));

        float cn = vnoise(wp * 0.62 + vec2(4.0, 1.0));
        float crack = (1.0 - smoothstep(0.0, 0.030, abs(cn - 0.5))) * smoothstep(0.35, 0.65, vnoise(wp * 0.21 + vec2(8.0, 2.0)));
        float cn2 = vnoise(wp * 1.7 + vec2(11.0, 3.0));
        crack += 0.55 * (1.0 - smoothstep(0.0, 0.022, abs(cn2 - 0.5))) * smoothstep(0.50, 0.78, vnoise(wp * 0.33 + 4.0));

        vec3 iceN = normalize(vec3((n2 - 0.5) * 0.07, 1.0, (vnoise(wp * 1.9 + vec2(6.1, 2.4)) - 0.5) * 0.07));
        vec3 R = reflect(-V, iceN);
        R.y = abs(R.y) + 0.015;
        R = normalize(R);
        vec3 skyR = sky_gradient(R, L);
        float fres = 0.05 + 0.95 * pow(1.0 - max(dot(N, V), 0.0), 4.0);
        float sd = max(dot(R, L), 0.0);
        vec3 deep = vec3(0.004, 0.030, 0.052) * (0.50 + 1.0 * n1);
        vec3 iceCol = deep + skyR * skyR * (fres * 0.85 + 0.10) + skyR * 0.10;
        iceCol += vec3(0.012, 0.060, 0.085) * pow(1.0 - max(dot(N, V), 0.0), 2.5);
        iceCol += u_sun_col * (pow(sd, 380.0) * 2.8 + pow(sd, 30.0) * 0.16);
        iceCol += vec3(0.34, 0.50, 0.64) * crack * 0.36;
        vec4 rp = u_reflect_vp * vec4(v_world, 1.0);
        vec2 ruv = rp.xy / max(rp.w, 0.0001) * 0.5 + 0.5;
        ruv += (iceN.xz * 0.013);
        if (u_reflect_enabled > 0.5 && rp.w > 0.0 &&
            ruv.x > 0.0 && ruv.x < 1.0 && ruv.y > 0.0 && ruv.y < 1.0) {
            vec4 reflected = texture2D(u_reflection, ruv);
            float mask = smoothstep(0.0, 0.025, reflected.a);
            // The scene target is already tone-mapped. Convert back to a
            // rough linear approximation before the shared final grading.
            vec3 rc = pow(max(reflected.rgb, vec3(0.0)), vec3(2.2));
            iceCol = mix(iceCol, rc, mask * (0.22 + 0.53 * fres));
        }

        vec3 sN = normalize(vec3((n2 - 0.5) * 0.22, 1.0, (vnoise(wp * 2.1 + 9.0) - 0.5) * 0.22));
        float sNdl = clamp((dot(sN, L) + 0.38) / 1.38, 0.0, 1.0);
        vec3 sAlb = vec3(0.74, 0.78, 0.90) * (0.88 + 0.24 * n2);
        vec3 sAmb = mix(u_ground_amb, u_sky_amb, sN.y * 0.5 + 0.5);
        vec3 snowCol = sAlb * (u_sun_col * sNdl + sAmb);
        col = mix(iceCol, snowCol, cover);
    } else {
        float wrap = 0.25;
        float specAmt = 0.0;
        float specPow = 32.0;
        float sparkleAmt = 0.0;
        float trans = 0.0;
        float needleFill = 0.0;

        if (mat < 0.5) {
            // ---------------- SNOW GROUND AND FEN BOG ----------------
            // uv.x blends from snowfield (0) to exposed frozen bog (1): the
            // bog keeps the snow's micro-relief but loses the bright wind
            // streaks, glitter and mirror-like highlight.
            float bog = clamp(v_uv.x, 0.0, 1.0);
            vec2 wp = v_world.xz;
            float d1 = fbm3(wp * 0.13 + vec2(1.7, 4.2));
            float d2 = vnoise(wp * 0.85 + vec2(9.3, 2.1));
            albedo *= mix(0.82 + 0.26 * d1, 0.86 + 0.24 * d1, bog) + 0.07 * d2 * (1.0 - 0.6 * bog);
            // Frozen bog: bright rime pockets and pale frosted stubble over the
            // snow, so the mire keeps the same cold palette as the open fields.
            float frost = 0.0;
            if (bog > 0.002) {
                float fm = fbm3(wp * 0.21 + vec2(6.3, 2.8));
                float fm2 = vnoise(wp * 1.55 + vec2(2.2, 8.4));
                frost = smoothstep(0.32, 0.62, fm + (fm2 - 0.5) * 0.22);
                vec3 frostCol = vec3(0.70, 0.78, 0.90) * (0.88 + 0.20 * fm2);
                albedo = mix(albedo, frostCol, bog * frost * 0.74);
                float stubble = smoothstep(0.70, 0.90, vnoise(wp * 2.7 + vec2(4.1, 1.3)))
                    * smoothstep(0.42, 0.64, fm);
                albedo = mix(albedo, vec3(0.50, 0.47, 0.42), bog * stubble * 0.34);
                // Frozen bog is rough and porous; a touch of blue skylight
                // scattering keeps shaded hollows luminous next to the snow.
                albedo += vec3(0.024, 0.034, 0.052) * bog * (1.0 - 0.45 * frost);
            }
            // Cheap noise-derived normal perturbation: wind-packed ripples and
            // little drifts that catch the low sun.
            float gx = vnoise(wp * 0.42 + vec2(3.1, 8.7)) - 0.5;
            float gz = vnoise(wp * 0.42 + vec2(13.7, 1.9)) - 0.5;
            float hx = vnoise(wp * 1.45 + vec2(5.3, 2.1)) - 0.5;
            float hz = vnoise(wp * 1.45 + vec2(9.9, 6.4)) - 0.5;
            N = normalize(N + vec3(gx * 0.24 + hx * 0.11, 0.0, gz * 0.24 + hz * 0.11));
            ndl = dot(N, L);
            // wind-blown spindrift streaks sliding across the snow
            float wc = dot(wp, vec2(0.80, 0.60));
            float wc2 = dot(wp, vec2(-0.60, 0.80));
            float s1 = vnoise(vec2(wc * 0.22 - u_time * 0.55, wc2 * 0.95 + 2.0));
            float s2 = vnoise(vec2(wc * 0.09 - u_time * 0.33, wc2 * 0.42 + 7.0));
            float drift = smoothstep(0.54, 0.88, s1 * 0.62 + s2 * 0.48);
            albedo += vec3(0.032, 0.032, 0.038) * drift * ao * (1.0 - bog);
            float bare = bog * 0.42 * (1.0 - 0.60 * frost);
            snowMask = clamp(1.0 - bare, 0.0, 1.0);
            wrap = mix(0.38, 0.24, bare);
            specAmt = mix(0.26, 0.06, bare);
            specPow = mix(22.0, 15.0, bog);
            sparkleAmt = clamp(1.0 - 0.86 * bare, 0.0, 1.0);
        } else if (mat < 1.5) {
            // ---------------- PINE FOLIAGE ----------------
            // Smooth snow caps over dark green needles. The snow amount is
            // carried by the mesh (1 across the inner cap, tapering toward the
            // drooping needle tips) so the cover stays continuous; a whisper of
            // fine grain only keeps it from looking plastic.
            float f1 = vnoise(v_world.xz * 1.25 + vec2(v_world.y * 0.85, 3.0));
            float f2 = vnoise(vec2(v_world.x * 2.7 + v_world.y * 1.6, v_world.z * 2.7 - v_world.y * 1.2) + 7.0);
            float grain = f1 * 0.6 + f2 * 0.4;
            float snowT = smoothstep(0.38, 0.64, snowMask + (grain - 0.5) * 0.07 * (4.0 * snowMask * (1.0 - snowMask)));
            vec3 snowCol = vec3(0.80, 0.86, 0.985) * (0.95 + 0.08 * grain);
            albedo = mix(albedo, snowCol, snowT);
            snowMask = snowT;
            wrap = mix(0.06, 0.42, snowT);
            specAmt = snowT * 0.28;
            specPow = 18.0;
            sparkleAmt = snowT * 0.42;
            trans = (1.0 - snowT) * 0.10;
            // Snow bounces a lot of skylight back up under the boughs; this
            // keeps shaded needles a deep green instead of crushed black.
            needleFill = (1.0 - snowT) * ao;
        } else if (mat < 2.5) {
            // ---------------- ROCK / BARK ----------------
            float rn = fbm3(v_world.xz * 0.9 + vec2(v_world.y, v_world.y) * 0.55);
            albedo *= 0.72 + 0.56 * rn;
            if (mat > 2.15) {
                // Soft fur catches the cool ambient light on the unlit side.
                snowMask = 0.0;
                albedo *= 0.94 + 0.12 * vnoise(v_world.xz * 16.0 + v_world.y * 8.0);
            }
            wrap = mix(0.10, 0.36, snowMask);
            specAmt = snowMask * 0.28;
            specPow = 18.0;
            sparkleAmt = snowMask * 0.4;
        } else {
            // ---------------- MOUNTAINS ----------------
            // Vertex colour is bare rock; snow is decided per pixel from the
            // interpolated slope plus layered crag, rib and strata noise, so
            // snowfields, cliff bands and exposed rock ribs stay crisp even
            // where the far mesh is coarse.
            float mn = fbm3(v_world.xz * 0.0065 + vec2(0.0, v_world.y * 0.010));
            float mn2 = vnoise(v_world.xz * 0.036 + vec2(v_world.y * 0.050, 3.1));
            float rib = vnoise(vec2(dot(v_world.xz, vec2(0.034, 0.021)) + mn * 2.2, v_world.y * 0.0045 + 1.7));
            float strata = vnoise(vec2(v_world.y * 0.055 + mn * 2.5, dot(v_world.xz, vec2(0.0085, 0.0125))));
            float steep = 1.0 - clamp(N.y, 0.0, 1.0);
            float alt = smoothstep(80.0, 420.0, v_world.y);
            float rockDrive = steep * 0.92
                + (mn - 0.5) * 0.22
                + (mn2 - 0.5) * 0.10
                + (rib - 0.5) * 0.30
                + (strata - 0.5) * 0.08
                - (alt - 0.42) * 0.26
                + (0.55 - snowMask) * 0.35;
            float snowT = 1.0 - smoothstep(0.47, 0.57, rockDrive);
            vec3 rockDark = vec3(0.030, 0.034, 0.050);
            vec3 rockMid = vec3(0.075, 0.074, 0.090);
            vec3 rockWarm = vec3(0.120, 0.100, 0.085);
            vec3 rock = mix(rockDark, rockMid, strata);
            rock = mix(rock, rockWarm, smoothstep(0.52, 0.86, rib) * 0.55);
            rock *= 0.68 + 0.58 * rib + 0.28 * (mn2 - 0.5);
            rock *= 0.86 + 0.28 * mn;
            vec3 snowC = mix(vec3(0.62, 0.70, 0.88), vec3(0.82, 0.88, 0.98),
                smoothstep(0.25, 0.75, mn2 * 0.5 + strata * 0.5 + 0.15 * mn));
            albedo = mix(rock, snowC, snowT);
            snowMask = snowT;
            wrap = mix(0.05, 0.30, snowT);
            specAmt = snowT * 0.11;
            specPow = 16.0;
            sparkleAmt = snowT * 0.16;
        }

        float sunNdl = clamp((ndl + wrap) / (1.0 + wrap), 0.0, 1.0);
        float litSide = smoothstep(-0.08, 0.22, ndl);
        float shadow = shadow_factor(v_world, N, L);
        vec3 direct = u_sun_col * (sunNdl * litSide * shadow);
        vec3 amb = mix(u_ground_amb, u_sky_amb, N.y * 0.5 + 0.5) * ao;
        amb += vec3(0.10, 0.19, 0.15) * needleFill;
        vec3 lit = albedo * (direct + amb);
        lit += albedo * u_sun_col * (trans * litSide * shadow * 0.6);

        if (specAmt > 0.001) {
            vec3 H = normalize(L + V);
            float ndh = max(dot(N, H), 0.0);
            float spec = pow(ndh, specPow) * specAmt * shadow * litSide;
            lit += u_sun_col * spec * 0.8;
            if (sparkleAmt > 0.001) {
                vec2 sc = v_world.xz * 11.0 + vec2(v_world.y * 3.7, v_world.y * 2.9);
                float g = vnoise(sc + V.xz * 2.5 + L.xz * 1.5);
                float g2 = vnoise(sc * 2.3 - V.xz * 1.7);
                float gl = smoothstep(0.80, 0.97, g * 0.65 + g2 * 0.45);
                float tw = 0.65 + 0.35 * sin(u_time * 5.0 + g * 61.0);
                float facing = pow(clamp(dot(N, normalize(L + V)), 0.0, 1.0), 3.0);
                lit += u_sun_col * (gl * tw * facing * sparkleAmt * shadow * litSide * 1.5);
            }
        }
        if (mat > 2.15 && mat < 2.5) {
            lit += albedo * vec3(0.12, 0.16, 0.24) * u_night;
        }
        col = lit;
        // Warm spill from the cabin windows and lantern, pooled on the snow
        // and the logs around it during the night.
        vec3 wd = u_warm_pos - v_world;
        float wd2 = dot(wd, wd);
        float watt = 1.0 / (1.0 + 0.30 * wd2 + 0.055 * wd2 * wd2);
        float wndl = clamp(dot(N, wd * inversesqrt(wd2 + 0.0001)) * 0.72 + 0.28, 0.0, 1.0);
        col += albedo * u_warm_col * watt * wndl;
        vec3 fd = u_fire_pos - v_world;
        float fd2 = dot(fd, fd);
        float fndl = clamp(dot(N, fd * inversesqrt(fd2 + 0.001)) * 0.7 + 0.3, 0.0, 1.0);
        float flicker = 0.88 + 0.12 * sin(u_time * 8.1) * sin(u_time * 4.7);
        // Warm orange pool: gentle in daylight, the main light source at night.
        float fireGain = mix(0.35, 1.0, u_night) * flicker;
        col += albedo * vec3(1.0, 0.36, 0.085) * (2.7 * u_fire_power * fireGain)
             * fndl / (1.0 + 0.26 * fd2 + 0.004 * fd2 * fd2);
    }

    col = apply_fog(col, v_world);
    col = tonemap(col);
    float dn = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    col += (dn - 0.5) / 255.0;
    // Alpha carries the scene distance (square-root encoded over 0..300 m) so
    // the volumetric fog pass can reconstruct the depth of every pixel even
    // though the render target has no readable depth attachment.
    float sceneDist = length(v_world - u_cam_pos);
    float depthA = sqrt(clamp(sceneDist * (1.0 / 300.0), 0.0, 1.0));
    gl_FragColor = vec4(col, depthA);
}
"#;

// ----------------------------------------------------------------------------

pub const SHADOW_VERTEX: &str = r#"#version 100
attribute vec3 position;
uniform mat4 Model;
uniform mat4 u_light_vp;
void main() {
    gl_Position = u_light_vp * Model * vec4(position, 1.0);
}
"#;

pub const SHADOW_FRAGMENT: &str = r#"#version 100
precision highp float;
void main() {
    float d = min(gl_FragCoord.z, 0.9995);
    vec4 enc = vec4(1.0, 255.0, 65025.0, 16581375.0) * d;
    enc = fract(enc);
    enc -= enc.yzww * vec4(1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0, 0.0);
    gl_FragColor = enc;
}
"#;

// ----------------------------------------------------------------------------

pub const SKY_VERTEX: &str = r#"#version 100
attribute vec3 position;
uniform vec3 u_cam_right;
uniform vec3 u_cam_up;
uniform vec3 u_cam_fwd;
uniform float u_tan_half_fov;
uniform float u_aspect;
varying vec3 v_dir;
void main() {
    // Reconstruct a view ray for every pixel. A clip-space quad covers the
    // entire target even when looking up or rolling the camera.
    v_dir = u_cam_fwd + u_cam_right * position.x * u_tan_half_fov * u_aspect
                       + u_cam_up * position.y * u_tan_half_fov;
    gl_Position = vec4(position.xy, 0.9999, 1.0);
}
"#;

pub const SKY_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec3 v_dir;

uniform vec3 u_sun_dir;
uniform vec3 u_fog_cool;
uniform vec3 u_fog_warm;
uniform float u_time;
uniform float u_exposure;
uniform float u_night;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm3(vec2 p) {
    float s = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        s += a * vnoise(p);
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return s;
}

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

// One layer of point stars on a jittered grid in (azimuth, elevation) space.
float star_layer(vec2 uv, float cells, float density, float seed) {
    vec2 g = uv * cells;
    vec2 id = floor(g) + seed;
    vec2 f = fract(g);
    float h = hash21(id);
    if (h < density) {
        return 0.0;
    }
    vec2 pos = vec2(hash21(id + 3.17), hash21(id + 9.41)) * 0.70 + 0.15;
    float d = length(f - pos);
    float mag = (h - density) / (1.0 - density);
    float size = mix(0.035, 0.095, mag * mag);
    float tw = 0.78 + 0.22 * sin(u_time * (1.1 + 2.4 * mag) + h * 91.0);
    return (1.0 - smoothstep(0.0, size, d)) * (0.30 + 0.70 * mag) * tw;
}

vec3 night_sky(vec3 d, vec3 L, float h, float sd) {
    vec2 dh = normalize(d.xz + vec2(0.00001, 0.0));
    vec2 lh = normalize(L.xz + vec2(0.00001, 0.0));
    float az = dot(dh, lh);
    vec3 zen = vec3(0.005, 0.010, 0.034);
    vec3 mid = vec3(0.014, 0.032, 0.090);
    vec3 low = vec3(0.038, 0.068, 0.150);
    vec3 horMoon = vec3(0.20, 0.27, 0.46);
    vec3 horCold = vec3(0.045, 0.075, 0.165);
    vec3 sky = mix(mid, zen, smoothstep(0.08, 0.70, h));
    sky = mix(low, sky, smoothstep(0.0, 0.22, h));
    float hz = pow(1.0 - h, 5.0);
    vec3 horizon = mix(horCold, horMoon, pow(max(az, 0.0), 3.0));
    vec3 c = mix(sky, horizon, hz);

    // Stars: two layers of point stars fading into the horizon haze.
    vec2 suv = vec2(atan(d.x, d.z) * 0.15915494, asin(clamp(d.y, -1.0, 1.0)) * 0.31830989);
    float starVis = smoothstep(0.015, 0.22, d.y);
    float stars = star_layer(suv, 130.0, 0.868, 11.0);
    stars += 0.55 * star_layer(suv + vec2(0.37, 0.11), 235.0, 0.862, 37.0);
    vec3 starCol = mix(vec3(0.75, 0.85, 1.0), vec3(1.0, 0.93, 0.82), hash21(floor(suv * 130.0)));
    c += starCol * stars * starVis * 1.25;

    // Faint milky band across the sky.
    float bandDist = dot(d, normalize(vec3(0.55, 0.35, -0.76))) / 0.17;
    float band = exp(-bandDist * bandDist);
    float mw = fbm3(suv * 24.0 + vec2(3.0, 7.0));
    c += vec3(0.030, 0.042, 0.080) * band * smoothstep(0.32, 0.78, mw) * starVis;

    // Aurora curtains hanging along the northern sky.
    float azim = atan(d.x, -d.z);
    float el = asin(clamp(d.y, -1.0, 1.0));
    float wob = 0.34 + 0.085 * vnoise(vec2(azim * 1.5 + u_time * 0.012, 2.0))
              + 0.045 * vnoise(vec2(azim * 3.7 - u_time * 0.017, 7.0));
    float edge = el - wob;
    float curtain = smoothstep(-0.015, 0.02, edge) * exp(-max(edge, 0.0) * 4.6);
    float rays = 0.35 + 0.65 * vnoise(vec2(azim * 22.0 + u_time * 0.045, el * 2.2 + 1.0));
    float rays2 = 0.30 + 0.70 * vnoise(vec2(azim * 6.5 - u_time * 0.03, 4.2));
    float aur = pow(max(curtain * rays * smoothstep(0.35, 0.85, rays2), 0.0), 1.25) * 0.55;
    float north = smoothstep(-1.7, 0.1, azim) * (1.0 - smoothstep(1.3, 2.7, azim));
    vec3 aurCol = mix(vec3(0.10, 0.85, 0.48), vec3(0.34, 0.26, 0.74), clamp(edge * 3.2, 0.0, 1.0));
    c += aurCol * aur * north * 1.15;

    // High thin night cirrus, lit faintly by the moon.
    if (d.y > 0.012) {
        vec2 cp = d.xz / (d.y + 0.11);
        cp = vec2(cp.x * 0.55 + cp.y * 0.25, cp.y * 1.35 - cp.x * 0.35);
        float n = fbm3(cp * 0.9 + vec2(u_time * 0.006, 0.0));
        float n2 = fbm3(cp * vec2(2.3, 3.6) + vec2(11.0, 4.0));
        float cl = smoothstep(0.50, 0.78, n * 0.72 + n2 * 0.34);
        float fade = smoothstep(0.02, 0.20, d.y) * (1.0 - smoothstep(0.55, 0.95, d.y) * 0.7);
        float lit = pow(max(dot(d, L), 0.0), 2.0);
        vec3 cloudCol = mix(vec3(0.018, 0.026, 0.055), vec3(0.24, 0.32, 0.52), lit);
        cloudCol += vec3(0.30, 0.40, 0.62) * pow(max(dot(d, L), 0.0), 12.0) * 0.9;
        c = mix(c, cloudCol, cl * fade * 0.60);
    }

    // Moon disc with soft maria, plus a cold halo.
    float disc = smoothstep(0.99955, 0.99980, sd);
    vec3 moonN = normalize(cross(L, vec3(0.0, 1.0, 0.0)));
    vec2 mp = vec2(dot(d, moonN), d.y) * 26.0;
    float maria = 0.78 + 0.22 * vnoise(mp + vec2(4.0, 1.0));
    vec3 moonCol = vec3(0.92, 0.95, 1.0) * (2.6 * mix(1.0, maria, disc));
    c = mix(c, moonCol, disc);
    c += vec3(0.42, 0.55, 0.88) * (pow(sd, 240.0) * 0.85 + pow(sd, 40.0) * 0.22 + pow(sd, 9.0) * 0.07);
    return c;
}

void main() {
    vec3 d = normalize(v_dir);
    vec3 L = u_sun_dir;
    float sd = max(dot(d, L), 0.0);
    float h = clamp(d.y, 0.0, 1.0);
    vec3 c;
    if (u_night > 0.5) {
        c = night_sky(d, L, h, sd);
    } else {
        vec2 dh = normalize(d.xz + vec2(0.00001, 0.0));
        vec2 lh = normalize(L.xz + vec2(0.00001, 0.0));
        float az = dot(dh, lh);

        vec3 zen = vec3(0.020, 0.060, 0.22);
        vec3 mid = vec3(0.080, 0.205, 0.50);
        vec3 low = vec3(0.34, 0.43, 0.68);
        vec3 horWarm = vec3(1.38, 0.60, 0.21);
        vec3 horRose = vec3(0.82, 0.44, 0.47);
        vec3 horCool = vec3(0.38, 0.37, 0.59);

        vec3 sky = mix(mid, zen, smoothstep(0.08, 0.70, h));
        sky = mix(low, sky, smoothstep(0.0, 0.22, h));

        float hz = pow(1.0 - h, 5.0);
        vec3 horizon = mix(horCool, horRose, smoothstep(-0.25, 0.70, az));
        horizon = mix(horizon, horWarm, pow(max(az, 0.0), 3.0) * 0.92);
        c = mix(sky, horizon, hz);

        // forward scattering glow around the low sun
        c += vec3(1.15, 0.55, 0.20) * (pow(sd, 14.0) * 0.42 + pow(sd, 80.0) * 0.85);
        // sun disc
        float disc = smoothstep(0.99935, 0.99982, sd);
        c += vec3(1.0, 0.80, 0.50) * disc * 14.0;
        c += vec3(1.0, 0.62, 0.30) * pow(sd, 420.0) * 2.5;

        // high thin cirrus
        if (d.y > 0.012) {
            vec2 cp = d.xz / (d.y + 0.11);
            cp = vec2(cp.x * 0.55 + cp.y * 0.25, cp.y * 1.35 - cp.x * 0.35);
            float n = fbm3(cp * 0.9 + vec2(u_time * 0.006, 0.0));
            float n2 = fbm3(cp * vec2(2.3, 3.6) + vec2(11.0, 4.0));
            float cl = smoothstep(0.50, 0.78, n * 0.72 + n2 * 0.34);
            float fade = smoothstep(0.02, 0.20, d.y) * (1.0 - smoothstep(0.55, 0.95, d.y) * 0.7);
            float lit = pow(max(dot(d, L), 0.0), 2.0);
            vec3 cloudCol = mix(vec3(0.24, 0.22, 0.40), vec3(1.40, 0.58, 0.30), lit);
            cloudCol += vec3(0.9, 0.5, 0.3) * pow(max(dot(d, L), 0.0), 12.0) * 1.8;
            c = mix(c, cloudCol, cl * fade * 0.66);
        }
    }

    c = mix(c, u_fog_cool * 0.9, (1.0 - smoothstep(-0.10, 0.0, d.y)));

    c = aces(c * u_exposure);
    c = pow(c, vec3(1.0 / 2.2));
    float dn = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    c += (dn - 0.5) / 255.0;
    gl_FragColor = vec4(c, 1.0);
}
"#;

// ----------------------------------------------------------------------------

pub const SNOW_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
uniform mat4 Projection;
uniform vec3 u_cam_pos;
varying vec2 v_uv;
varying vec4 v_col;
varying vec4 v_shape;
varying float v_dist;
void main() {
    v_dist = length(position - u_cam_pos);
    v_uv = texcoord;
    v_col = color0 / 255.0;
    // normal.x = per-flake seed, normal.y = near-lens bokeh, normal.z = crystal kind
    v_shape = normal;
    gl_Position = Projection * vec4(position, 1.0);
}
"#;

pub const SNOW_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 v_uv;
varying vec4 v_col;
varying vec4 v_shape;
varying float v_dist;
uniform sampler2D u_scene;
uniform vec2 u_texel;

// Six-armed dendrite in the unit disc. The flake is built from a main arm per
// 60-degree sector plus two pairs of side twigs, so large flakes drifting past
// the camera read as real crystals instead of round blobs. Arm thickness is
// given in screen pixels (pxRadius) so the shape stays crisp at every size.
float dendrite(float r, float ang, float seed, float pxRadius) {
    float sector = 1.04719755;
    float phi = mod(ang - seed * 2.3 + sector * 0.5, sector) - sector * 0.5;
    float aph = abs(phi);
    // Mirror into the upper half of the sector so twigs work on both sides.
    vec2 p = vec2(cos(aph), sin(aph)) * r;
    float w = clamp(1.05 / max(pxRadius, 1.0), 0.030, 0.150);
    float soft = w * 0.55;
    float arm = (1.0 - smoothstep(soft, w, p.y)) * (1.0 - smoothstep(0.86, 1.0, p.x));
    arm *= smoothstep(0.02, 0.10, p.x);
    vec2 d = vec2(0.5, 0.8660254);
    vec2 b = p - vec2(0.46, 0.0);
    float t = dot(b, d);
    float perp = abs(b.x * d.y - b.y * d.x);
    float wt = w * 0.82;
    float br = (1.0 - smoothstep(wt * 0.55, wt, perp)) * smoothstep(0.0, 0.04, t) * (1.0 - smoothstep(0.12, 0.28, t));
    b = p - vec2(0.70, 0.0);
    t = dot(b, d);
    perp = abs(b.x * d.y - b.y * d.x);
    br = max(br, (1.0 - smoothstep(wt * 0.55, wt, perp)) * smoothstep(0.0, 0.035, t) * (1.0 - smoothstep(0.07, 0.19, t)));
    return max(arm, br);
}

void main() {
    // The scene pass stores distance in alpha (square-root encoded over
    // 0..300 m); flakes behind opaque geometry are hidden.
    float d = texture2D(u_scene, gl_FragCoord.xy * u_texel).a;
    if (v_dist > d * d * 300.0) discard;
    vec2 q = v_uv * 2.0 - 1.0;
    float r = length(q);
    if (r > 1.0) discard;
    float seed = v_shape.x;
    float bokeh = v_shape.y;
    float crystal = v_shape.z;
    float pxRadius = v_shape.w;

    float ang = atan(q.y, q.x + 0.00001);
    // Soft, slightly irregular disc so flakes never look like stamped circles.
    float wob = 1.0 + 0.06 * sin(ang * 3.0 + seed * 17.0) + 0.035 * sin(ang * 5.0 - seed * 31.0);
    float rr = r * wob;
    float disc = (1.0 - smoothstep(0.10, 1.0, rr));
    disc *= disc;
    float core = (1.0 - smoothstep(0.0, 0.55, rr));

    vec3 col = v_col.rgb;
    // How much of the flake resolves as a crystal: tiny or far flakes stay as
    // soft round sparkles, larger near ones open into a six-armed star.
    float c = crystal * smoothstep(2.3, 5.2, pxRadius);
    vec3 tint = mix(col, vec3(1.0), core * 0.30 * c);

    // Out-of-focus flakes near the lens get a soft lens disc with a brighter rim.
    float rim = mix(1.0, 0.62 + 0.42 * smoothstep(0.40, 0.90, r), bokeh);
    float softA = disc * (0.62 + 0.38 * core) * rim;
    softA *= 1.0 - smoothstep(0.88, 1.0, r);

    float starA = 0.0;
    if (c > 0.001) {
        float star = dendrite(r, ang, seed, pxRadius);
        float halo = disc * 0.20 + core * 0.30;
        starA = max(star * 0.92, halo);
        starA *= 1.0 - smoothstep(0.88, 1.0, r);
    }
    float a = mix(softA, starA, c) * v_col.a;
    if (a < 0.004) discard;
    gl_FragColor = vec4(tint, clamp(a, 0.0, 1.0));
}
"#;

// ----------------------------------------------------------------------------

pub const FOG_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 v_uv;

uniform sampler2D u_scene;
uniform sampler2D u_shadow_map;
uniform vec3 u_cam_pos;
uniform vec3 u_cam_right;
uniform vec3 u_cam_up;
uniform vec3 u_cam_fwd;
uniform float u_tan_half_fov;
uniform float u_aspect;
uniform vec3 u_sun_dir;
uniform vec3 u_fog_cool;
uniform vec3 u_fog_warm;
uniform float u_fog_density;
uniform float u_time;
uniform float u_exposure;
uniform mat4 u_light_vp;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float unpack_depth(vec4 c) {
    return dot(c, vec4(1.0, 1.0 / 255.0, 1.0 / 65025.0, 1.0 / 16581375.0));
}

// Single-tap sun visibility for a fog sample. Rays are jittered along their
// length, so tree trunks and boughs cut soft, animated shafts through the mist.
float fog_lit(vec3 p) {
    vec4 lp = u_light_vp * vec4(p, 1.0);
    vec3 proj = lp.xyz / lp.w * 0.5 + 0.5;
    if (proj.x < 0.008 || proj.x > 0.992 || proj.y < 0.008 || proj.y > 0.992 || proj.z > 0.995) {
        return 1.0;
    }
    float d = unpack_depth(texture2D(u_shadow_map, proj.xy));
    return step(proj.z - 0.0022, d);
}

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    float da = texture2D(u_scene, v_uv).a;
    float sceneD = da * da * 300.0;
    vec2 ndc = v_uv * 2.0 - 1.0;
    vec3 dir = normalize(u_cam_fwd
        + u_cam_right * (ndc.x * u_aspect * u_tan_half_fov)
        + u_cam_up * (ndc.y * u_tan_half_fov));

    float tMax = min(sceneD, 130.0);
    float t0 = 0.0;
    const float SLAB_TOP = 8.0;
    if (u_cam_pos.y > SLAB_TOP) {
        if (dir.y > -0.002) {
            gl_FragColor = vec4(0.0);
            return;
        }
        t0 = (SLAB_TOP - u_cam_pos.y) / dir.y;
        if (t0 >= tMax) {
            gl_FragColor = vec4(0.0);
            return;
        }
    } else if (dir.y > 0.002) {
        tMax = min(tMax, (SLAB_TOP - u_cam_pos.y) / dir.y);
    }
    if (tMax <= t0 + 0.05) {
        gl_FragColor = vec4(0.0);
        return;
    }

    float span = tMax - t0;
    float dt = span * (1.0 / 11.0);
    float jitter = hash21(gl_FragCoord.xy * 0.371 + 2.3);
    float T = 1.0;
    vec3 L = vec3(0.0);
    float mu = max(dot(dir, u_sun_dir), 0.0);
    float phase = 0.90 + 0.90 * pow(mu, 5.0) + 0.55 * pow(mu, 22.0);
    float wind = u_time;

    for (int i = 0; i < 11; i++) {
        float t = t0 + (float(i) + jitter) * dt;
        vec3 p = u_cam_pos + dir * t;
        // Two slowly drifting layers of noise: broad banks plus finer curls.
        vec2 q1 = p.xz * 0.055 + vec2(wind * 0.040, wind * 0.017) + vec2(p.y * 0.040);
        vec2 q2 = p.xz * 0.145 + vec2(-wind * 0.026, wind * 0.034) + vec2(p.y * 0.085, 11.0);
        float n1 = vnoise(q1);
        float n2 = vnoise(q2);
        float n = n1 * 0.62 + n2 * 0.38;
        float bank = smoothstep(0.44, 0.66, n + 0.10 * (n1 - 0.5));
        // Low mist pools in the lake basin and valley floor. The same noise
        // that makes a bank also gives it depth, so thick billows roll up over
        // thin ribbons with clear pockets of air in between. A wisp of thin
        // haze reaches higher to carry the sun shafts through the trees.
        float h = max(p.y + 2.50, 0.0);
        float scaleH = 0.80 + 2.15 * n1;
        float dens = exp(-h / scaleH) * (0.025 + 2.7 * bank);
        dens += 0.105 * exp(-h / 4.2) * (0.35 + 0.65 * bank);
        dens *= smoothstep(0.8, 4.5, t);
        float sigma = u_fog_density * dens;
        float lit = fog_lit(p);
        float a = 1.0 - exp(-sigma * dt);
        vec3 amb = u_fog_cool * (0.30 + 0.12 * n2);
        vec3 sun = u_fog_warm * phase * mix(0.32, 1.10, lit);
        L += T * a * (amb + sun);
        T *= 1.0 - a;
    }

    float fogA = 1.0 - T;
    vec3 fogC = L / max(fogA, 0.0001);
    fogC = pow(aces(fogC * u_exposure), vec3(1.0 / 2.2));
    float dn = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    fogC += (dn - 0.5) / 255.0;
    gl_FragColor = vec4(clamp(fogC, 0.0, 1.0), clamp(fogA, 0.0, 1.0));
}
"#;

// ----------------------------------------------------------------------------

pub const POST_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
varying vec2 v_uv;
void main() {
    v_uv = texcoord;
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
"#;

pub const POST_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 v_uv;
uniform sampler2D u_scene;
uniform sampler2D u_fog;
uniform vec2 u_fog_texel;
uniform vec2 u_texel;
uniform float u_time;
uniform float u_night;
uniform sampler2D u_bloom;
uniform vec2 u_bloom_texel;
uniform float u_bloom_amt;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec3 fetch(vec2 uv) {
    return texture2D(u_scene, uv).rgb;
}

void main() {
    vec2 uv = v_uv;
    vec2 px = u_texel;

    // Compact FXAA-style edge-directed blend on display-referred colours.
    vec3 rgbM = fetch(uv);
    vec3 rgbNW = fetch(uv + vec2(-1.0, -1.0) * px);
    vec3 rgbNE = fetch(uv + vec2(1.0, -1.0) * px);
    vec3 rgbSW = fetch(uv + vec2(-1.0, 1.0) * px);
    vec3 rgbSE = fetch(uv + vec2(1.0, 1.0) * px);
    float lM = luma(rgbM);
    float lNW = luma(rgbNW);
    float lNE = luma(rgbNE);
    float lSW = luma(rgbSW);
    float lSE = luma(rgbSE);
    float lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
    float lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
    vec2 dir = vec2(-((lNW + lNE) - (lSW + lSE)), (lNW + lSW) - (lNE + lSE));
    float dirReduce = max((lNW + lNE + lSW + lSE) * 0.03125, 0.0078125);
    float rcp = 1.0 / (min(abs(dir.x), abs(dir.y)) + dirReduce);
    dir = clamp(dir * rcp, vec2(-8.0), vec2(8.0)) * px;
    vec3 rgbA = 0.5 * (fetch(uv + dir * (1.0 / 3.0 - 0.5)) + fetch(uv + dir * (2.0 / 3.0 - 0.5)));
    vec3 rgbB = rgbA * 0.5 + 0.25 * (fetch(uv + dir * -0.5) + fetch(uv + dir * 0.5));
    float lB = luma(rgbB);
    vec3 col = rgbM;
    if (lB >= lMin && lB <= lMax) {
        col = rgbB;
    } else {
        float lA = luma(rgbA);
        if (lA >= lMin && lA <= lMax) {
            col = rgbA;
        }
    }

    // Volumetric fog buffer (rendered at half resolution) is softened with a
    // small tent before blending so ray-march jitter turns into smooth mist
    // instead of pixel speckle. It blends in display space before the grade so
    // it picks up the same grain and vignette as the rest of the frame.
    vec2 ft = u_fog_texel;
    vec4 fog = texture2D(u_fog, uv) * 0.20;
    vec2 f15 = ft * 1.75;
    vec2 f30 = ft * 3.5;
    fog += (texture2D(u_fog, uv + vec2(f15.x, 0.0)) + texture2D(u_fog, uv - vec2(f15.x, 0.0))
        + texture2D(u_fog, uv + vec2(0.0, f15.y)) + texture2D(u_fog, uv - vec2(0.0, f15.y))) * 0.07;
    fog += (texture2D(u_fog, uv + f15) + texture2D(u_fog, uv - f15)
        + texture2D(u_fog, uv + vec2(f15.x, -f15.y)) + texture2D(u_fog, uv + vec2(-f15.x, f15.y))) * 0.045;
    fog += (texture2D(u_fog, uv + vec2(f30.x, 0.0)) + texture2D(u_fog, uv - vec2(f30.x, 0.0))
        + texture2D(u_fog, uv + vec2(0.0, f30.y)) + texture2D(u_fog, uv - vec2(0.0, f30.y))) * 0.04;
    fog /= 0.20 + 4.0 * 0.07 + 4.0 * 0.045 + 4.0 * 0.04;
    col = mix(col, fog.rgb, clamp(fog.a, 0.0, 1.0));

    // Bloom: additive glow gathered from the bright parts of the scene (sun,
    // moon, cabin panes, lantern, icicles, eyeshine and snow sparkle).
    if (u_bloom_amt > 0.001) {
        vec2 bt = u_bloom_texel * 0.6;
        vec3 bl = texture2D(u_bloom, uv).rgb * 0.40
            + (texture2D(u_bloom, uv + vec2(bt.x, 0.0)).rgb
                + texture2D(u_bloom, uv - vec2(bt.x, 0.0)).rgb
                + texture2D(u_bloom, uv + vec2(0.0, bt.y)).rgb
                + texture2D(u_bloom, uv - vec2(0.0, bt.y)).rgb) * 0.15;
        col += bl * u_bloom_amt;
    }

    // Gentle split-tone grade: cool shadows, warm highlights.
    float l = luma(col);
    col = mix(col, col * vec3(0.94, 0.98, 1.07), (1.0 - smoothstep(0.0, 0.45, l)) * 0.5);
    col = mix(col, col * vec3(1.05, 1.0, 0.94), smoothstep(0.55, 1.0, l) * 0.5);
    // A touch of contrast and saturation so the snow keeps its depth.
    col = (col - 0.5) * 1.05 + 0.5;
    col = mix(vec3(luma(col)), col, 1.06);
    // Night grade: cold moonlit blue cast with a whisper of lifted blacks.
    // Warm highlights (cabin light, eyeshine) keep most of their warmth.
    float warmth = clamp((col.r - col.b) * 1.6, 0.0, 1.0);
    vec3 nightCast = col * vec3(0.88, 0.95, 1.10) + vec3(0.004, 0.008, 0.018);
    col = mix(col, nightCast, u_night * 0.7 * (1.0 - 0.62 * warmth));

    // Vignette
    vec2 q = uv * 2.0 - 1.0;
    float vig = 1.0 - 0.30 * smoothstep(0.55, 1.45, length(q * vec2(0.95, 1.05)));
    col *= vig;

    // Fine grain to keep gradients alive
    float g = hash12(gl_FragCoord.xy + fract(u_time) * 61.0) - 0.5;
    col += g * 0.012;

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
"#;

pub const BLOOM_PREFILTER_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 v_uv;
uniform sampler2D u_scene;
uniform vec2 u_texel;
uniform float u_threshold;

vec3 tap(vec2 uv) {
    vec3 c = texture2D(u_scene, uv).rgb;
    float br = max(c.r, max(c.g, c.b));
    float knee = 0.11;
    float soft = clamp(br - u_threshold + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 0.0001);
    float contrib = max(soft, br - u_threshold) / max(br, 0.0001);
    return c * contrib;
}

void main() {
    // Four bilinear taps covering the 4x4 scene block behind each bloom texel:
    // tiny bright highlights (sparkles, icicles) survive downsampling.
    vec2 d = u_texel * 1.5;
    vec3 c = tap(v_uv + vec2(-d.x, -d.y)) + tap(v_uv + vec2(d.x, -d.y))
           + tap(v_uv + vec2(-d.x, d.y)) + tap(v_uv + vec2(d.x, d.y));
    gl_FragColor = vec4(c * 0.25, 1.0);
}
"#;

pub const BLOOM_BLUR_FRAGMENT: &str = r#"#version 100
precision highp float;
varying vec2 v_uv;
uniform sampler2D u_image;
uniform vec2 u_dir;

void main() {
    vec3 c = texture2D(u_image, v_uv).rgb * 0.227027;
    c += (texture2D(u_image, v_uv + u_dir * 1.384615).rgb
        + texture2D(u_image, v_uv - u_dir * 1.384615).rgb) * 0.316216;
    c += (texture2D(u_image, v_uv + u_dir * 3.230769).rgb
        + texture2D(u_image, v_uv - u_dir * 3.230769).rgb) * 0.070270;
    gl_FragColor = vec4(c, 1.0);
}
"#;

pub const MIST_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Projection;
uniform vec3 u_cam_pos;
varying vec2 v_uv;
varying vec4 v_col;
varying float v_dist;
void main() {
    v_uv = texcoord;
    v_col = color0 / 255.0;
    v_dist = length(position - u_cam_pos);
    gl_Position = Projection * vec4(position, 1.0);
}
"#;

pub const MIST_FRAGMENT: &str = r#"#version 100
precision highp float;
uniform sampler2D u_scene;
uniform vec2 u_texel;
varying vec2 v_uv;
varying vec4 v_col;
varying float v_dist;
void main() {
    float depth = texture2D(u_scene, gl_FragCoord.xy * u_texel).a;
    if (v_dist > depth * depth * 300.0) discard;
    vec2 p = v_uv * 2.0 - 1.0;
    float a = max(1.0 - dot(p,p), 0.0);
    a = a * a * v_col.a;
    if (a < 0.004) discard;
    gl_FragColor = vec4(v_col.rgb, a);
}
"#;
