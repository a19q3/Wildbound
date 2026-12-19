#version 440 core
// #extension GL_ARB_texture_storage : require

#include <constants.glsl>

#define LIGHTING_TYPE LIGHTING_TYPE_REFLECTION

#define LIGHTING_REFLECTION_KIND LIGHTING_REFLECTION_KIND_GLOSSY

#if (FLUID_MODE == FLUID_MODE_LOW)
    #define LIGHTING_TRANSPORT_MODE LIGHTING_TRANSPORT_MODE_IMPORTANCE
#elif (FLUID_MODE >= FLUID_MODE_MEDIUM)
    #define LIGHTING_TRANSPORT_MODE LIGHTING_TRANSPORT_MODE_RADIANCE
#endif

#define LIGHTING_DISTRIBUTION_SCHEME LIGHTING_DISTRIBUTION_SCHEME_MICROFACET

#define LIGHTING_DISTRIBUTION LIGHTING_DISTRIBUTION_BECKMANN

#define HAS_SHADOW_MAPS

#include <globals.glsl>
#include <random.glsl>

layout(location = 0) in vec3 f_pos;
layout(location = 1) flat in uint f_pos_norm;
layout(location = 3) in vec2 f_uv_pos;

layout(set = 2, binding = 0)
uniform texture2D t_col_light;
layout(set = 2, binding = 1)
uniform sampler s_col_light;
layout(set = 2, binding = 2)
uniform utexture2D t_kind;
layout(set = 2, binding = 3)
uniform sampler s_kind;

layout (std140, set = 3, binding = 0)
uniform u_locals {
    mat4 model_mat;
    ivec4 atlas_offs;
    float load_time;
};

layout(location = 0) out vec4 tgt_color;
layout(location = 1) out uvec4 tgt_mat;

#include <sky.glsl>
#include <light.glsl>
#include <lod.glsl>

float vmin(vec2 v) {
    return min(v.x, v.y);
}

void main() {
    // First 3 normals are negative, next 3 are positive
    const vec3 normals[8] = vec3[](vec3(-1,0,0), vec3(1,0,0), vec3(0,-1,0), vec3(0,1,0), vec3(0,0,-1), vec3(0,0,1), vec3(0,0,0), vec3(0,0,0));

    vec2 f_uv_pos = f_uv_pos + atlas_offs.xy;
    float f_light, f_glow, f_ao, f_sky_exposure;
    uint f_kind;
    vec3 f_col = greedy_extract_col_light_kind_terrain(t_col_light, s_col_light, t_kind, f_uv_pos, f_light, f_glow, f_ao, f_sky_exposure, f_kind);

    uint f_mat = MAT_BLOCK;

#ifdef EXPERIMENTAL_BAREMINIMUM
    tgt_color = vec4(simple_lighting(f_pos.xyz, f_col, f_light), 1);
#else

    vec3 face_norm = normals[(f_pos_norm >> 29) & 0x7u];
    vec3 f_norm = face_norm;

    #ifdef EXPERIMENTAL_BRICKLOREN
        vec3 pos = f_pos + focus_off.xyz;
        const vec3 bk_sz = vec3(2, 2, 2);
        vec3 sz = vec3(1.0 + mod(floor(pos.z * bk_sz.z + floor(pos.x) + floor(pos.y) - 0.01), 2.0) * (bk_sz.x - 1), 1.0 + mod(floor(pos.z * bk_sz.z + floor(pos.x) + floor(pos.y) + 0.99), 2.0) * (bk_sz.y - 1), bk_sz.z);
        vec3 fp = pos * sz;
        vec3 clamped = min(floor(fp.xyz) + 1.0 - 0.07 * sz, max(floor(fp.xyz) - 0.07 * sz, fp.xyz));
        f_norm.xyz += (fp.xyz - clamped) * 5.0 * sign(1.0 - f_norm) * max(1.0 - length(f_pos - cam_pos.xyz) / 64.0, 0);
        f_norm = normalize(f_norm);
        f_col /= 1.0 + length((fp - clamped) * sign(1.0 - f_norm)) * 2;
    #endif

    // Whether this face is facing fluid or not.
    bool faces_fluid = bool((f_pos_norm >> 28) & 0x1u);

    vec3 cam_to_frag = normalize(f_pos - cam_pos.xyz);
    vec3 view_dir = -cam_to_frag;

#if (SHADOW_MODE == SHADOW_MODE_CHEAP || SHADOW_MODE == SHADOW_MODE_MAP || FLUID_MODE >= FLUID_MODE_MEDIUM)
    float f_alt = alt_at(f_pos.xy);
#elif (SHADOW_MODE == SHADOW_MODE_NONE || FLUID_MODE == FLUID_MODE_LOW)
    float f_alt = f_pos.z;
#endif

    float alpha = 1.0;
    // TODO: Possibly angle with water surface into account?  Since we can basically assume it's horizontal.
    const float n2 = 1.5;
    const float R_s2s0 = pow(abs((1.0 - n2) / (1.0 + n2)), 2);
    const float R_s1s0 = pow(abs((1.3325 - n2) / (1.3325 + n2)), 2);
    const float R_s2s1 = pow(abs((1.0 - 1.3325) / (1.0 + 1.3325)), 2);
    const float R_s1s2 = pow(abs((1.3325 - 1.0) / (1.3325 + 1.0)), 2);
    float fluid_alt = max(f_pos.z + 1, floor(f_alt + 1));
    float R_s = faces_fluid ? mix(R_s2s1 * R_s1s0, R_s1s0, medium.x) : mix(R_s2s0, R_s1s2 * R_s2s0, medium.x);

    vec3 k_a = vec3(1.0);
    vec3 k_d = vec3(1.0);
    vec3 k_s = vec3(R_s);

    // Follow the same low terrace as the feeding survey. Stable shallow
    // streaks soften the edge without painting standing water or timber.
    if (farm_bank.w > 0.0 && f_norm.z > 0.5 && !faces_fluid &&
        (f_kind == BLOCK_GRASS || f_kind == BLOCK_EARTH || f_kind == BLOCK_SAND)) {
        vec3 delta = f_pos - farm_bank.xyz;
        float radius2 = dot(delta.xy, delta.xy);
        if (delta.z <= 0.01 && delta.z >= -4.01 && radius2 < 576.0) {
            vec2 uv = delta.xy * vec2(0.003, 0.009);
            float warp = noise_2d(uv.yx * 0.83 + 0.63);
            float pools = noise_2d(uv + vec2(0.026, 0.043) * warp);
            float grass = noise_2d(uv.yx * vec2(4.6, 12.0));
            float edge = smoothstep(0.12, 0.73, pools + 0.23 * grass);
            float seep = 1.0 - smoothstep(64.0, 576.0, radius2);
            float damp = farm_bank.w * seep * (0.37 + 0.63 * edge)
                       * smoothstep(0.2, 0.86, f_sky_exposure);
            vec3 tint = f_kind == BLOCK_GRASS ? vec3(0.28, 0.63, 0.69) : vec3(0.43, 0.48, 0.51);
            f_col *= mix(vec3(1.0), tint * (0.88 + 0.22 * grass), damp);
            k_s += vec3(0.021 * damp * edge);
        }
    }

    float f_alpha = 1.0;
    #ifdef RAIN_ENABLED
        #if (REFLECTION_MODE >= REFLECTION_MODE_MEDIUM)
            if (rain_density > 0 && !faces_fluid && f_norm.z > 0.5) {
                vec3 pos = f_pos + focus_off.xyz;
                vec3 drop_density = vec3(2, 2, 2);
                vec3 drop_pos = pos + vec3(pos.zz, 0) + vec3(0, 0, -tick.x * 1.0);
                drop_pos.z += noise_2d(floor(drop_pos.xy * drop_density.xy) * 13.1) * 10;
                vec2 cell2d = floor(drop_pos.xy * drop_density.xy);
                drop_pos.z *= 0.5 + hash_fast(uvec3(cell2d, 0));
                vec3 cell = vec3(cell2d, floor(drop_pos.z * drop_density.z));

                #if (REFLECTION_MODE >= REFLECTION_MODE_HIGH)
                    float puddle = clamp((noise_2d((f_pos.xy + focus_off.xy + vec2(0.1, 0)) * 0.02) - 0.5) * 20.0, 0.0, 1.0)
                        * min(rain_density * 10.0, 1.0)
                        * clamp((f_sky_exposure - 0.95) * 50.0, 0.0, 1.0);
                #else
                    const float puddle = 1.0;
                #endif

                #if (REFLECTION_MODE >= REFLECTION_MODE_HIGH)
                    if (puddle > 0.0) {
                        f_alpha = puddle * 0.2 * max(1.0 + cam_to_frag.z, 0.3);
                        #ifdef EXPERIMENTAL_PUDDLEDETAILS
                            float t0 = sin(tick_loop(2.0 * PI, 8.0, f_pos.x * 3));
                            float t1 = sin(tick_loop(2.0 * PI, 3.5, -f_pos.x * 6));
                            float h = (noise_2d((f_pos.xy + focus_off.xy) * 0.3) - 0.5) * t0
                                + (noise_2d((f_pos.xy + focus_off.xy) * 0.6) - 0.5) * t1;
                            float hx = (noise_2d((f_pos.xy + focus_off.xy + vec2(0.1, 0)) * 0.3) - 0.5) * t0
                                + (noise_2d((f_pos.xy + focus_off.xy + vec2(0.1, 0)) * 0.6) - 0.5) * t1;
                            float hy = (noise_2d((f_pos.xy + focus_off.xy + vec2(0, 0.1)) * 0.3) - 0.5) * t0
                                + (noise_2d((f_pos.xy + focus_off.xy + vec2(0, 0.1)) * 0.6) - 0.5) * t1;
                            f_norm.xy += mix(vec2(0), vec2(h - hx, h - hy) / 0.1 * 0.03, puddle);
                        #endif
                        alpha = mix(1.0, 0.2, puddle);
                        f_col.rgb *= mix(1.0, 0.7, puddle);
                        k_s = mix(k_s, vec3(0.7, 0.7, 1.0), puddle);
                        f_mat = MAT_PUDDLE;
                    }
                #endif

                if (rain_occlusion_at(f_pos.xyz + vec3(0, 0, 0.25)) > 0.5) {
                    if (fract(hash(fract(vec4(cell, 0) * 0.01))) < rain_density * 2.0) {
                        vec3 off = vec3(hash_fast(uvec3(cell * 13)), hash_fast(uvec3(cell * 5)), 0);
                        vec3 near_cell = (cell + 0.5 + (off - 0.5) * 0.5) / drop_density;

                        float dist = length((drop_pos - near_cell) * vec3(1, 1, 0.5));
                        float drop_rad = 0.075 + puddle * 0.05;
                        float distort = max(1.0 - abs(dist - drop_rad) * 100, 0) * 1.5 * max(drop_pos.z - near_cell.z, 0);
                        k_a += distort;
                        k_d += distort;
                        k_s += distort;

                        f_norm.xy += (drop_pos - near_cell).xy
                            * max(1.0 - abs(dist - drop_rad) * 30, 0)
                            * 500.0
                            * max(drop_pos.z - near_cell.z, 0)
                            * sign(dist - drop_rad)
                            * max(drop_pos.z - near_cell.z, 0);
                    }
                }
            }
        #endif
    #endif

    #if (REFLECTION_MODE >= REFLECTION_MODE_MEDIUM)
    // Reflections on ice
    if (f_kind == BLOCK_ICE && f_norm.z == 1.0) {
        f_alpha = min(f_alpha, 0.3);
        k_s = mix(k_s, vec3(0.7, 0.7, 1.0), 0.5);
    }
    #endif

#if (SHADOW_MODE == SHADOW_MODE_CHEAP || SHADOW_MODE == SHADOW_MODE_MAP)
    vec4 f_shadow = textureMaybeBicubic(t_horizon, s_horizon, pos_to_tex(f_pos.xy));
    float sun_shade_frac = horizon_at2(f_shadow, f_alt, f_pos, sun_dir);
#elif (SHADOW_MODE == SHADOW_MODE_NONE)
    float sun_shade_frac = 1.0;
#endif
    sun_shade_frac *= bell_light(f_pos, sun_dir.xyz);
    float moon_shade_frac = bell_light(f_pos, moon_dir.xyz);

    DirectionalLight sun_info = get_sun_info(sun_dir, sun_shade_frac, /*sun_pos*/f_pos);
    DirectionalLight moon_info = get_moon_info(moon_dir, moon_shade_frac/*, light_pos*/);

    #ifdef EXPERIMENTAL_DIRECTIONALSHADOWMAPTEXELGRID
        float offset_scale = 0.5;
        vec3 offset_one = dFdx(f_pos) * offset_scale;
        vec3 offset_two = dFdy(f_pos) * offset_scale;
        vec3 one_up = f_pos + offset_one;
        vec3 one_down = f_pos - offset_one;
        vec3 two_up = f_pos + offset_two;
        vec3 two_down = f_pos - offset_two;

        // Adjust this to change the size of the grid cells relative to the
        // number of shadow texels
        float grid_cell_to_texel_ratio = 32.0;

        vec2 shadowTexSize = textureSize(sampler2DShadow(t_directed_shadow_maps, s_directed_shadow_maps), 0) / grid_cell_to_texel_ratio;

        vec4 one_up_shadow_tex = texture_mat * vec4(one_up, 1.0);
        vec2 oust_snap = floor(one_up_shadow_tex.xy * shadowTexSize / one_up_shadow_tex.w);
        vec4 one_down_shadow_tex = texture_mat * vec4(one_down, 1.0);
        vec2 odst_snap = floor(one_down_shadow_tex.xy * shadowTexSize / one_down_shadow_tex.w);
        vec4 two_up_shadow_tex = texture_mat * vec4(two_up, 1.0);
        vec2 tust_snap = floor(two_up_shadow_tex.xy * shadowTexSize / two_up_shadow_tex.w);
        vec4 two_down_shadow_tex = texture_mat * vec4(two_down, 1.0);
        vec2 tdst_snap = floor(two_down_shadow_tex.xy * shadowTexSize / two_down_shadow_tex.w);
        float border = length(max(abs(oust_snap - odst_snap), abs(tust_snap - tdst_snap)));

        if (border != 0.0) {
            tgt_color = vec4(vec3(0.0, 0.7, 0.2), 1.0);
            return;
        }
    #endif

    float max_light = 0.0;

    // Compute attenuation due to water from the camera.
    vec3 mu = faces_fluid ? MU_WATER : vec3(0.0);
    // NOTE: Default intersection point is camera position, meaning if we fail to intersect we assume the whole camera is in water.
    // Computing light attenuation from water.
    vec3 cam_attenuation = compute_attenuation_point(f_pos, -view_dir, mu, fluid_alt, cam_pos.xyz);

    // Prevent the sky affecting light when underground
    float not_underground = clamp((f_pos.z - f_alt) / 128.0 + 1.0, 0.0, 1.0);

    // To account for prior saturation
    #if (FLUID_MODE == FLUID_MODE_LOW)
        f_light = f_light * sqrt(f_light);
    #else
        f_light = faces_fluid ? not_underground : f_light * sqrt(f_light);
    #endif

    vec3 emitted_light = vec3(1.0);
    vec3 reflected_light = vec3(1.0);

    float sun_diffuse = get_sun_diffuse2(sun_info, moon_info, f_norm, view_dir, f_pos, mu, cam_attenuation, fluid_alt, k_a/* * (shade_frac * 0.5 + light_frac * 0.5)*/, k_d, k_s, alpha, f_norm, 1.0, emitted_light, reflected_light);
    max_light += sun_diffuse;

    emitted_light *= f_light;
    reflected_light *= f_light;
    max_light *= f_light;

    // TODO: Apply AO after this
    vec3 glow = glow_light(f_pos) * (pow(f_glow, 3) * 5 + pow(f_glow, 2.0) * 2) * pow(max(dot(face_norm, f_norm), 0), 2);
    reflected_light += glow * cam_attenuation;

    max_light += lights_at(f_pos, f_norm, view_dir, mu, cam_attenuation, fluid_alt, k_a, k_d, k_s, alpha, f_norm, 1.0, emitted_light, reflected_light);

    emitted_light *= mix(1.0, f_ao, 0.5);
    reflected_light *= mix(1.0, f_ao, 0.5);

    float point_shadow = shadow_at(f_pos, f_norm);
    reflected_light *= point_shadow;
    emitted_light *= point_shadow;

    #ifndef EXPERIMENTAL_NOCAUSTICS
        #if (FLUID_MODE >= FLUID_MODE_MEDIUM)
            if (faces_fluid) {
                vec3 wpos = f_pos + vec3(focus_off.xy, 0);
                vec3 spos = (wpos + (fluid_alt - wpos.z) * vec3(sun_dir.xy, 0)) * 0.25;
                reflected_light += caustics(spos.xy * 1.0, tick.x * 0.5)
                    * 3
                    / (1.0 + pow(abs(fluid_alt - wpos.z) * 0.075, 2))
                    * cam_attenuation
                    * max(dot(f_norm, -sun_dir.xyz), 0)
                    * sun_diffuse
                    * sun_info.shadow
                    * f_light;
            }
        #endif
    #endif

    vec3 f_chunk_pos = f_pos - (model_mat[3].xyz - focus_off.xyz);
    #ifdef EXPERIMENTAL_NONOISE
        float noise = 0.0;
    #else
        #ifdef EXPERIMENTAL_BRICKLOREN
            float noise = hash(vec4(floor(clamped), 0)) * 2 + hash(vec4(floor(clamped * 27 / sz), 0)) * 0.5;
        #else
            float noise = hash(vec4(floor(f_chunk_pos * 3.0 - f_norm * 0.5), 0));//0.005/* - 0.01*/;
        #endif
    #endif

    const float A = 0.055;
    const float W_INV = 1 / (1 + A);
    const float W_2 = W_INV * W_INV;
    const float NOISE_FACTOR = 0.015;
    vec3 noise_delta = (sqrt(f_col) * W_INV + noise * NOISE_FACTOR);
    vec3 col = noise_delta * noise_delta * W_2;
    vec3 surf_color = illuminate(max_light, view_dir, col * emitted_light, col * reflected_light);
    #ifdef EXPERIMENTAL_SNOWGLITTER
    if (f_kind == BLOCK_SNOW || f_kind == BLOCK_ART_SNOW) {
        float cam_distance = distance(cam_pos.xyz, f_pos);
        vec3 pos = f_pos + focus_off.xyz;

        float map = max(noise_3d(pos), 0.0);

        vec4 lpos = vec4(floor(pos * 35.0), 0.0);

        vec3 n = normalize(vec3(hash(lpos + 128), hash(lpos - 435), hash(lpos + 982)));

        float s = pow(abs(dot(n, view_dir)), 4.0);

        surf_color += pow(map * s, 10.0) * 5.0 / max(1.0, cam_distance * 0.5);
    }
    #endif

    // The ochre face, the exposed lip and the return vent all share
    // the pump clock. Only the surface moves. Keep both paths walkable.
    if (sill_pos.w > 0.0) {
        vec3 lip = f_pos - sill_pos.xyz;
        bool face = sill_state.x < 0.5 && abs(lip.y + 0.5) < 0.01 &&
                    abs(lip.x) < 0.5 && abs(lip.z - 0.5) < 0.5;
        bool floor_lip = sill_state.x > 0.5 && abs(lip.z) < 0.01 &&
                         abs(lip.x) < 0.5 && abs(lip.y) < 0.5;
        bool rear = abs(lip.y - 2.5) < 0.01 && abs(lip.x + 0.5) < 1.0 &&
                    lip.z > -1.0 && lip.z < 2.0;
        float phase = sill_pos.w - 1.0;
        // The rake leaves one block of damp, visibly layered earth at
        // the east threshold. Match the collision cell on the server.
        vec3 bank = lip - vec3(2.0, -1.0, 0.5);
        if (sill_state.w < -0.5 && all(lessThan(abs(bank), vec3(0.501)))) {
            float along = bank.x + bank.y;
            float level = bank.z + 0.032 * sin(7.0 * along) + 0.014 * sin(18.0 * along + bank.z);
            float strata = smoothstep(0.05, 0.93, fract(level * 4.5));
            float tooth = smoothstep(0.75, 0.98, cos(39.0 * bank.y + bank.x));
            float rake = tooth * smoothstep(0.22, 0.49, bank.z);
            vec3 loam = mix(vec3(0.19, 0.055, 0.026), vec3(0.51, 0.214, 0.083), strata);
            surf_color = mix(surf_color, loam * (1.0 - 0.35 * rake), 0.86);
        }
        if (face || floor_lip) {
            vec2 uv = face ? vec2(lip.x, lip.z - 0.5) : lip.xy;
            float beat = pow(0.5 + 0.5 * cos(6.283185 * phase), 6.0);
            float flex = sill_state.y;
            float heat = sill_flow.w;
            float crust = sill_flow.z / 6.0;
            float radius = length(uv * vec2(1.04, 0.94));
            float theta = atan(uv.y, uv.x + 0.00001);
            float vein = radius * (1.0 + 0.045 * sin(5.0 * theta + 0.8)
                                           + 0.03 * cos(11.0 * theta));
            float aperture = 0.18 - 0.09 * flex + beat * (0.025 + 0.02 * heat);
            float inside = 1.0 - smoothstep(aperture - 0.018, aperture, vein);
            vec3 tissue = mix(vec3(0.025, 0.25, 0.23), vec3(0.94, 0.12, 0.025), heat);
            float ring = abs(fract((vein - aperture) * 10.0 + 0.5) - 0.5);
            float ridge = 1.0 - smoothstep(0.06, 0.14 + 0.21 * crust, ring);
            float edge = 1.0 - smoothstep(0.39, 0.48, radius);
            float chalk = edge * ridge * (1.0 - inside);
            float grain = 0.86 + 0.14 * sin(37.0 * theta + 51.0 * radius);
            vec3 calcium = mix(vec3(0.84, 0.43, 0.12), vec3(1.27, 1.12, 0.84), crust);
            surf_color = mix(surf_color, tissue * (0.52 + 0.4 * beat), edge * (0.34 + 0.6 * inside));
            surf_color = mix(surf_color, calcium * grain, chalk * (0.67 + 0.32 * crust));
            // Claypalm stamps the outer lip, leaving the living centre clear.
            if (floor_lip && sill_state.w > 0.5) {
                float dry = max(0.0, (sill_state.w - 1.0) * 0.5);
                float remaining = min(4.0, (sill_state.w - 0.5) * 8.0);
                vec2 palm = uv - vec2(0.0, -0.305);
                float pad = length(palm * vec2(0.66, 1.0));
                vec2 fingers = vec2(abs(palm.x), palm.y);
                float outer = length((fingers - vec2(0.114, 0.092)) * vec2(1.0, 0.57));
                float inner = length((fingers - vec2(0.038, 0.119)) * vec2(1.0, 0.57));
                // Erode the four toes in order, reading only the server's
                // rinse budget. Dry clay keeps the whole impression.
                float side = step(0.0, palm.x);
                outer += 0.2 * step(remaining, 0.5 + side * 3.0);
                inner += 0.2 * step(remaining, 1.5 + side);
                float tips = min(outer, inner);
                float speck = sin(167.0 * palm.x + 0.9 * sin(87.0 * palm.y)) * cos(122.0 * palm.y);
                float contour = min(pad + 0.006 * (4.0 - remaining), tips * 3.2) + 0.003 * speck;
                float mark = 1.0 - smoothstep(0.088, 0.107, contour);
                float rim = smoothstep(0.066, 0.091, contour);
                float stamp = 1.0 - smoothstep(0.005, 0.014, abs(pad - 0.051));
                float shine = pow(max(0.0, sin(palm.x * 27.0 + phase * 6.283185 + 0.18 * speck)), 6.0);
                vec3 clay = mix(vec3(0.35, 0.075, 0.026), vec3(0.86, 0.36, 0.12), dry);
                clay *= 0.98 + 0.09 * speck - 0.32 * rim;
                clay += vec3(0.47, 0.33, 0.19) * (stamp + shine * (1.0 - dry));
                float contact = 1.0 - smoothstep(0.10, 0.142, contour);
                surf_color = mix(surf_color * (1.0 - 0.36 * contact), clay, mark);
            }
            // A second amber ripple travels from the pore to the outer
            // growth rings on the warning beat. Keep the centre readable.
            if (sill_state.z < -0.5) {
                float wave = 0.19 + 0.23 * smoothstep(0.22, 0.66, phase);
                float crest = 1.0 - smoothstep(0.015, 0.049, abs(vein - wave));
                float call = smoothstep(0.17, 0.33, phase) * (1.0 - smoothstep(0.53, 0.69, phase));
                surf_color += vec3(0.92, 0.39, 0.045) * (0.24 + 0.76 * call) * crest * edge;
            }
            if (sill_state.z > 0.5 && heat < 0.15)
                surf_color += edge * vec3(0.015, 0.31, 0.29) * (0.6 + 0.4 * beat);
        }
        if (rear) {
            // Left groove is the rinse. Contraction shifts water to the
            // right groove. A drained wash leaves both bands dry.
            vec2 d = vec2(lip.x + 0.99, lip.x - 0.02);
            vec2 rate = sill_flow.xy;
            d += sin(lip.z * 5.0 + vec2(0.4, 2.1)) * 0.035;
            vec2 ribbon = (1.0 - smoothstep(rate * 0.046, rate * 0.046 + 0.03, abs(d)))
                        * step(vec2(0.5), rate) * (1.0 - smoothstep(0.7, 1.25, lip.z));
            float fall = 13.0 * lip.z + phase * 18.849556;
            float strands = sin(93.0 * lip.x + sin(fall + 22.0 * lip.x));
            float splash = 1.0 - smoothstep(0.0, 0.21, abs(lip.z));
            float glint = smoothstep(0.45, 1.2, strands + 0.62 * sin(fall + 11.0 * lip.x));
            float daylight = smoothstep(-0.03, 0.36, -sun_dir.z);
            vec3 jet = mix(vec3(0.065, 0.32, 0.39), vec3(0.64, 0.90, 0.92),
                           clamp(0.14 + glint * 0.61 + splash * 0.42, 0.0, 1.0));
            surf_color = mix(surf_color, jet * (0.32 + 0.68 * daylight), ribbon.x + ribbon.y);
        }
    }

    // An empty placement cell has no fragments. Outline its working
    // faces on the adjacent solids, including the top of its support.
    float side = select_pos.w >= 4 ? 0.5 : -0.5;
    ivec3 aimed = ivec3(floor(f_pos + f_norm * side)) - select_pos.xyz;
    bool selected = aimed == ivec3(0);
    bool intake = false;
    bool door = false;
    // Same local frame as the server recipe. The socket is the origin.
    if (select_pos.w >= 6) {
        int turn = (select_pos.w - 6) / 2;
        ivec2 front = turn == 0 ? ivec2(0,-1) : turn == 1 ? ivec2(1,0)
                    : turn == 2 ? ivec2(0,1) : ivec2(-1,0);
        int x = -aimed.x * front.y + aimed.y * front.x;
        int depth = -aimed.x * front.x - aimed.y * front.y;
        door = depth == -1 && x == 1 && (aimed.z == -1 || aimed.z == 0);
        intake = x == 1 && depth == 0;
        selected = door || (x >= -1 && x <= 2 && depth >= 0 && depth < 4
            && (aimed.z == 0 || (aimed.z == 1 && f_norm.z > 0.5)));
    }
    if (select_pos.w > 0 && selected) {
        if (select_pos.w == 1) {
            surf_color += (surf_color + 0.1) * 0.5;
        } else {
            vec3 margin = abs(fract(f_pos) - 0.5) * (vec3(1.0) - abs(f_norm));
            float outer = max(margin.x, max(margin.y, margin.z));
            float inner = margin.x + margin.y + margin.z - outer;
            bool blocked = (select_pos.w & 1) != 0;
            // A dark keyline works on sunlit grass. The cross also marks
            // an invalid face when hue alone would be hard to distinguish.
            float rim = smoothstep(0.40, 0.425, outer);
            float edge = smoothstep(0.435, 0.455, outer);
            float cross_mark = blocked ? (1.0 - smoothstep(0.015, 0.045, outer - inner))
                                       * (1.0 - smoothstep(0.21, 0.25, outer)) : 0.0;
            vec3 chalk = blocked ? vec3(1.9, 0.24, 0.06) : vec3(0.06, 1.45, 1.27);
            if (select_pos.w >= 6 && !blocked) {
                if (door) chalk = vec3(1.5, 1.4, 0.9);
                else if (intake) chalk = vec3(2.0, 0.72, 0.13);
                else if (aimed.xy == ivec2(0)) chalk = vec3(0.15, 0.86, 2.0);
            }
            surf_color = mix(surf_color, vec3(0.025, 0.07, 0.09), rim);
            surf_color = mix(surf_color, chalk, 0.10 + 0.90 * max(edge, cross_mark));
        }
    }
    
    #ifdef EXPERIMENTAL_SHOWCHUNKBORDERS
    float border_scale = 0.0001 * distance(cam_pos.xyz, f_pos);
    if (vmin(fract((f_pos.xy + focus_off.xy) / 32.0 + 1024) - border_scale * 0.5) < border_scale && f_norm.z > 0.5) {
        surf_color = vec3(1.0, 0.0, 0.0);
    }
    #endif

    tgt_color = vec4(surf_color, f_alpha);
    tgt_mat = uvec4(uvec3((f_norm + 1.0) * 127.0), f_mat);
#endif
}
