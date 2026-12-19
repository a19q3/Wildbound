#ifndef GLOBALS_GLSL
#define GLOBALS_GLSL

layout(std140, set = 0, binding = 0) uniform u_globals {
    mat4 view_mat;
    mat4 proj_mat;
    mat4 all_mat;
    vec4 cam_pos;
    vec4 focus_off;
    vec4 focus_pos;
    vec4 view_distance;
    // .x = time of day, repeats every day.
    // .y = a continuous value for what day it is. Repeats every `tick_overflow` for precisions sake.
    vec4 time_of_day;
    vec4 sun_dir;
    vec4 moon_dir;
    // .x = The `Time` resource, repeated every `tick_overflow`
    // .y = a floored (`Time` / `tick_overflow`)
    // .z = Time local to client, not synced between clients.
    vec4 tick;
    vec4 screen_res;
    uvec4 light_shadow_count;
    vec4 shadow_proj_factors;
    uvec4 medium;
    ivec4 select_pos;
    vec4 gamma_exposure;
    vec4 last_lightning;
    vec2 wind_vel;
    vec2 internal_res;
    float ambiance;
    // 0 - FirstPerson
    // 1 - ThirdPerson
    uint cam_mode;
    float sprite_render_distance;
    float u_rotation;
    float screen_fade;
    vec4 sill_pos;
    vec4 sill_flow;
    vec4 sill_state;
    vec4 tide_bell;
    vec4 farm_bank;
};

// Project the tidal bell in its model space. The sea, land and figures
// share the same receivers even when the full figure is beyond the frustum.
float bell_lobe(vec3 origin, vec3 ray, vec3 centre, vec3 axes) {
    vec3 p = (origin - centre) / axes;
    vec3 v = ray / axes;
    float t = -dot(p, v) / max(0.0001, dot(v, v));
    vec3 offset = p + max(t, 0.0) * v;
    return smoothstep(0.0, 0.12, t) * (1.0 - smoothstep(0.72, 1.18, dot(offset, offset)));
}

float bell_light(vec3 pos, vec3 direction) {
    if (tide_bell.w == 0.0 || direction.z >= -0.025) return 1.0;
    vec3 p = (pos - tide_bell.xyz) / 450.0;
    if (p.z > 1.25 || dot(p, p) > 36.0) return 1.0;
    // Inverse of the figure's -0.88 radian bearing and vertical offset.
    mat2 local = mat2(0.637151, 0.770739, -0.770739, 0.637151);
    p = vec3(local * p.xy, p.z + 0.125);
    vec3 v = vec3(local * -direction.xy, -direction.z);
    float turn = -0.32 + 0.77 * (tide_bell.w - 1.0);
    vec3 jaw = vec3(-0.15 - 0.46*cos(turn), 0.0, 0.33 + 0.46*sin(turn));
    float shelf = bell_lobe(p, v, vec3(0.37,0.0,0.23), vec3(0.69,0.69,0.29));
    float ridge = bell_lobe(p, v, vec3(0.47,-0.11,0.61), vec3(0.45,0.42,0.50));
    float head = bell_lobe(p, v, jaw, vec3(0.45,0.37,0.25));
    float dusk = smoothstep(0.025, 0.16, v.z);
    float range = 1.0 - smoothstep(20.0, 35.0, dot(p,p));
    return 1.0 - 0.76 * max(max(shelf, ridge), head) * dusk * range;
}

// The four connected water cells are one voxel below the D lip. Surface
// streaks split between the open channel and side vent. No fake water is
// drawn after diversion, and mineral tint never reaches unrelated pools.
vec4 wash_surface(vec4 water, vec3 pos, float up, float rain) {
    if (sill_pos.w == 0.0 || up < 0.5) return water;
    vec3 d = pos - sill_pos.xyz;
    vec2 uv = d.xy + vec2(0.5, -1.5);
    float edge = 1.0 - max(abs(uv.x), abs(uv.y));
    if (edge <= 0.0 || abs(d.z) > 0.45) return water;
    float head = sill_flow.x / 3.0;
    float vent = sill_flow.y / 3.0;
    float scale = sill_flow.z / 6.0;
    float beat = (sill_pos.w - 1.0) * 6.2831853;
    float bend = 0.7 * sin(uv.x*12.0 + uv.y*5.0 + beat);
    float wave = head * sin(15.0 * uv.y + bend + beat * sill_flow.x)
               + vent * sin(13.0 * uv.x - bend - beat * sill_flow.y);
    float bank = 1.0 - smoothstep(0.015, 0.21, edge + 0.036 * wave);
    float light = smoothstep(-0.03, 0.36, -sun_dir.z);
    vec3 tint = mix(vec3(0.48,1.04,1.09), vec3(1.20,0.83,0.54), scale);
    float turbulence = 0.30 * head + 0.68 * vent;
    float foam = bank * (0.32 + turbulence + 0.24 * wave)
               + 0.22 * head * smoothstep(0.72, 1.0, wave);
    // Two independent impacts directly below the grooves in terrain-frag.
    // The stronger jet throws a wider apron. Phase wraps at a whole pulse.
    vec2 offset = d.x + vec2(0.99, -0.02);
    float run = (2.5 - d.y) * 0.78;
    vec2 radius = sqrt(offset * offset + run * run) + 0.013 * wave;
    vec2 rate = vec2(head, vent);
    vec2 reach = 0.19 + 0.29 * rate;
    vec2 spray = 1.0 - smoothstep(0.04 * rate, reach, radius);
    vec2 crest = smoothstep(0.63, 0.98, sin(radius * 29.0 - 2.0 * beat + bend));
    vec2 rings = crest * (1.0 - smoothstep(reach, reach + 0.63, radius));
    float scatter = 0.5 + 0.5 * sin(97.0 * uv.x + 1.6 * wave) * cos(68.0 * run + bend);
    foam += dot(sqrt(rate), spray * (0.48 + 0.68 * scatter) + rings * (0.16 + 0.21 * scatter));
    foam = clamp(foam, 0.0, 1.0);
    vec3 glint = mix(vec3(0.09,0.16,0.21),vec3(0.76,0.93,0.94),light);
    water.rgb *= mix(tint, vec3(1.0), bank * 0.5);
    water.rgb = mix(water.rgb, glint, clamp(foam + rain * 0.14, 0.0, 0.82));
    water.a = max(water.a, 0.16 + 0.24 * smoothstep(0.0,0.7,edge) + 0.35 * foam);
    return water;
}

float distance_divider = 2.0;
float shadow_dithering = 0.5;

float tick_overflow = 300000.0;

// Get a scaled time with an offset that loops at a period.
float tick_loop(float period, float scale, float offset) {
    float loop = tick_overflow * scale;
    float rem = mod(loop, period);
    float rest = rem * tick.y;

    return mod(rest + tick.x * scale + offset, period);
}

float tick_loop(float period) {
    return tick_loop(period, 1.0, 0.0);
}

vec3 tick_loop(float period, vec3 scale, vec3 offset) {
    vec3 loop = tick_overflow * scale;
    vec3 rem = mod(loop, period);
    vec3 rest = rem * tick.y;

    return mod(rest + tick.x * scale + offset, period);
}

// Only works if t happened within tick_overflow
float time_since(float t) {
    return tick.x < t ? (tick_overflow - t + tick.x) : (tick.x - t);
}

#endif
