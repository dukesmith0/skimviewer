// Compiled by build.rs. The constants and structures match render.rs.

cbuffer Frame : register(b0) {
    row_major float4x4 clip;       // from mm, relative to the scene's center
    row_major float4x4 view;       // the same, rotated only: z points at the viewer
    float2 pixels;                 // size of the picture
    float pixels_per_mm;
    float edge_width;              // in pixels
    float edge_bias;               // how far edges are lifted toward the viewer, in clip depth
    uint highlight_count;
    uint pass_kind;                // 0 everything, 1 only what is highlighted, 2 only what is not
    uint finish;                   // 0 standard, 1 realistic
    float edge_strength;           // 0 to 1
    float veil;                    // how much of the color stays when seeing through, 0 to 1
    float2 unused;
    float4 floor_lines[2];         // cell at the top left pixel, cells per pixel right and down, cells until it has faded
    float4 cut;                    // what is above this plane is cut away: its normal, and its distance from the scene's center
    float4 accent, grid, edge;     // colors
};

struct Instance {
    float4 row0, row1, row2;
    uint color;                    // RGBA, red lowest
    uint state;                    // 1 highlighted, 2 has highlighted faces, 4 has highlighted edges, 8 one color for all faces
    uint first_face, first_segment;
    uint id;
    float size;                    // in mm
    uint2 pad;
};

StructuredBuffer<Instance> instances : register(t0);
StructuredBuffer<uint2> highlights : register(t1);   // instance ID, and face, or edge (top bit), or edge of such a face (second bit)
StructuredBuffer<uint> face_colors : register(t2);   // 0: use the instance's color
StructuredBuffer<float3> edge_points : register(t3);
StructuredBuffer<uint2> segments : register(t4);     // first of its two points, and edge

struct Cap {                       // a rectangle that covers a body's cut
    float3 corner; uint color;
    float3 across; uint id;
    float3 up; uint highlighted;
};
StructuredBuffer<Cap> caps : register(t0);

static const float outside = 2;                      // a place that is never drawn

float3 to_linear(float3 c) { return c <= 0.04045 ? c / 12.92 : pow(abs(c + 0.055) / 1.055, 2.4); }
float4 unpack(uint c) { return float4(uint3(c, c >> 8, c >> 16) & 255, c >> 24) / 255.0; }

bool listed(uint instance, uint element) {
    for (uint i = 0; i < highlight_count; i++)
        if (all(highlights[i] == uint2(instance, element))) return true;
    return false;
}

float3 place(Instance i, float3 p) {
    return float3(dot(i.row0, float4(p, 1)), dot(i.row1, float4(p, 1)), dot(i.row2, float4(p, 1)));
}

struct Surface {
    float4 position : SV_Position;
    float3 normal : NORMAL;
    nointerpolation float4 color : COLOR;
    nointerpolation uint2 id : ID;
    float kept : SV_ClipDistance;
};

float kept(float3 p) { return cut.w - dot(cut.xyz, p); }

Surface surface_vs(float3 position : POSITION, float3 normal : NORMAL, uint face : FACE, uint index : INSTANCE) {
    Instance i = instances[index];
    Surface o;
    float3 at = place(i, position);
    o.position = mul(clip, float4(at, 1));
    o.kept = kept(at);
    float3 n = float3(dot(i.row0.xyz, normal), dot(i.row1.xyz, normal), dot(i.row2.xyz, normal));
    o.normal = mul((float3x3)view, n);
    uint own = (i.state & 8) ? 0 : face_colors[i.first_face + face];
    float4 color = unpack(own ? own : i.color);
    bool highlighted = (i.state & 1) || ((i.state & 2) && listed(i.id, face));
    o.color = highlighted ? accent : float4(to_linear(color.rgb), color.a);
    o.id = uint2(i.id, face) + 1;
    if ((pass_kind == 1 && !highlighted) || (pass_kind == 2 && highlighted)) o.position = float4(outside, outside, outside, 1);
    return o;
}

float3 light(float3 color, float3 normal) {
    float3 n = normalize(normal);
    if (n.z < 0) n = -n; // the inside of an open shell
    color = lerp(0.018, 0.86, color); // no paint is perfectly black or white, and shape must stay visible in both
    static const float3 key = normalize(float3(-0.45, 0.65, 0.75));
    static const float3 fill = normalize(float3(0.8, -0.1, 0.55));
    float diffuse = 0.60 * saturate(dot(n, key)) + 0.18 * saturate(dot(n, fill)) + 0.10 * n.z;
    float ambient = 0.20 + 0.06 * n.y;
    float3 h = normalize(key + float3(0, 0, 1));
    float shine = saturate(dot(n, h));
    if (finish == 1) {
        // A dark floor, a bright horizon and a soft sky, seen in a satin surface.
        float3 r = reflect(float3(0, 0, -1), n);
        float sky = lerp(0.12, 0.85, smoothstep(-0.35, 0.65, r.y)) + 0.35 * exp(-18 * r.y * r.y);
        float edge = 0.18 + 0.6 * pow(1 - n.z, 4);
        return color * (diffuse + ambient) * 0.8 + lerp(color, 1, 0.45) * sky * edge + 0.35 * pow(shine, 60);
    }
    return color * (diffuse + ambient) + 0.05 * pow(shine, 24) + 0.03 * pow(1 - n.z, 3);
}

float4 surface_ps(Surface i) : SV_Target { return float4(light(i.color.rgb, i.normal), 1); }

uint2 id_ps(Surface i) : SV_Target { return i.id; }

// Weighted blended transparency (McGuire and Bavoil 2013): any number of layers in any order.
struct Layers { float4 sum : SV_Target0; float hidden : SV_Target1; };

Layers layers_ps(Surface i) {
    float facing = abs(normalize(i.normal).z);
    float alpha = i.color.a * lerp(0.55, 0.16, sqrt(facing)) * veil;
    float weight = alpha * clamp(300 * pow(1 - i.position.z, 3), 0.01, 300);
    Layers o;
    o.sum = float4(light(i.color.rgb, i.normal) * alpha, alpha) * weight;
    o.hidden = alpha;
    return o;
}

float4 screen_vs(uint v : SV_VertexID) : SV_Position { return float4(v == 1 ? 3 : -1, v == 2 ? 3 : -1, 0, 1); }

Texture2DMS<float4> layer_sum : register(t0);
Texture2DMS<float> layer_hidden : register(t1);

float4 blend_ps(float4 at : SV_Position, uint s : SV_SampleIndex) : SV_Target {
    float4 sum = layer_sum.Load(int2(at.xy), s);
    return float4(sum.rgb / max(sum.a, 1e-5), 1 - layer_hidden.Load(int2(at.xy), s));
}

float4 floor_ps(float4 at : SV_Position) : SV_Target {
    float2 cell = float2(dot(floor_lines[0].xyz, float3(1, at.xy)), dot(floor_lines[1].xyz, float3(1, at.xy)));
    float2 cells_per_pixel = max(float2(length(floor_lines[0].yz), length(floor_lines[1].yz)), 1e-9);
    float2 near_line = saturate(1.2 - abs(frac(cell + 0.5) - 0.5) / cells_per_pixel) * saturate(1.5 - 4 * cells_per_pixel);
    float fade = floor_lines[0].w > 0 ? saturate(1 - length(cell) / floor_lines[0].w) : 0;
    return float4(grid.rgb, max(near_line.x, near_line.y) * fade);
}

// What is inside a body: the line of sight from there into the kept half crosses its surface an odd number of times.
// This looks at every sample instead of clipping, as clipping can move the shared side of two triangles by a hair.
struct Inside {
    float4 position : SV_Position;
    sample float kept : KEPT;
};

Inside inside_vs(float3 position : POSITION, float3 normal : NORMAL, uint face : FACE, uint index : INSTANCE) {
    float3 at = place(instances[index], position);
    Inside o;
    o.position = mul(clip, float4(at, 1));
    o.kept = kept(at);
    return o;
}

void inside_ps(Inside i) { if (i.kept < 0) discard; }

struct CapPoint {
    float4 position : SV_Position;
    nointerpolation float3 color : COLOR;
    nointerpolation uint id : ID;
};

CapPoint cap_vs(uint v : SV_VertexID, uint index : INSTANCE) {
    Cap c = caps[index];
    static const uint corners[6] = {0, 1, 2, 2, 1, 3};
    uint corner = corners[v];
    CapPoint o;
    o.position = mul(clip, float4(c.corner + c.across * (corner & 1) + c.up * (corner >> 1), 1));
    o.color = c.highlighted ? accent.rgb : to_linear(unpack(c.color).rgb);
    o.id = c.id;
    return o;
}

// Hatched, as in a drawing. Neighbours differ in direction and distance of the lines.
float4 cap_ps(CapPoint i) : SV_Target {
    float3 color = light(i.color, mul((float3x3)view, cut.xyz));
    float point_size = edge_width / 1.3;
    float spacing = (8 + 3 * (i.id / 2 % 3)) * point_size;
    float along = (i.id & 1) ? i.position.x + i.position.y : i.position.x - i.position.y;
    float away = abs(frac(along / spacing) - 0.5) * spacing / sqrt(2.0);
    float ink = saturate(point_size * 0.5 + 0.5 - away) * 0.55;
    return float4(lerp(color, dot(color, 1) < 0.25 ? 0.5 : 0.01, ink), 1);
}

uint2 cap_id_ps(CapPoint i) : SV_Target { return uint2(i.id + 1, 0xffffffff); }

struct Line {
    float4 position : SV_Position;
    nointerpolation float4 color : COLOR;
    float kept : SV_ClipDistance;
};

// Two triangles per piece of an edge, so that edges have the same width on every screen.
Line edge_vs(uint v : SV_VertexID, uint index : INSTANCE) {
    Instance i = instances[index];
    uint2 segment = segments[i.first_segment + v / 6];
    float3 from = place(i, edge_points[segment.x]);
    float3 to = place(i, edge_points[segment.x + 1]);
    float4 a = mul(clip, float4(from, 1));
    float4 b = mul(clip, float4(to, 1));
    static const uint corners[6] = {0, 1, 2, 2, 1, 3};
    uint corner = corners[v % 6];
    float2 along = (b.xy - a.xy) * pixels;
    float size = length(along);
    along = size > 1e-6 ? along / size : float2(1, 0);
    float2 across = float2(-along.y, along.x);
    float4 at = (corner & 1) ? b : a;
    bool chosen = (i.state & 4) && listed(i.id, segment.y | 0x80000000);
    bool outline = (i.state & 1) || ((i.state & 4) && listed(i.id, segment.y | 0x40000000));
    bool highlighted = chosen || outline;
    float width = highlighted ? edge_width * 2.5 : edge_width;
    float end = (corner & 1) ? 1 : -1;
    at.xy += (across * ((corner & 2) ? 1 : -1) + along * end) * width / pixels;
    // The longer end goes on into the depth, or its own face would hide it. But not as far as an edge that is seen
    // almost end-on, because that would reach through what is in front.
    float most = 30 * edge_bias * width / edge_width;
    at.z += end * clamp((b.z - a.z) * width / max(size, 1e-6), -most, most);
    at.z = max(at.z - edge_bias * (highlighted ? 2 : 1), 0);
    Line o;
    o.position = at;
    o.kept = kept((corner & 1) ? to : from);
    // Edges of parts only a few pixels across would cover them completely.
    float fade = saturate((i.size * pixels_per_mm - 8) / 40);
    o.color = chosen ? accent : float4(edge.rgb, (outline ? 1 : edge_strength) * fade);
    if (o.color.a <= 0 || (pass_kind == 1 && !highlighted)) o.position = float4(outside, outside, outside, 1);
    return o;
}

float4 edge_ps(Line i) : SV_Target { return i.color; }

// The app's panels, as egui describes them: positions in points, colors already multiplied by their opacity, and
// everything blended as it is stored, not as light.
cbuffer Panel : register(b1) { float2 points_across; };
Texture2D panel_texture : register(t0);
SamplerState panel_sampler : register(s0);

struct PanelVertex {
    float4 position : SV_Position;
    float2 uv : TEXCOORD;
    float4 color : COLOR;
};

PanelVertex panel_vs(float2 position : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    PanelVertex o;
    o.position = float4(position.x / points_across.x * 2 - 1, 1 - position.y / points_across.y * 2, 0, 1);
    o.uv = uv;
    o.color = color;
    return o;
}

float4 panel_ps(PanelVertex i) : SV_Target { return i.color * panel_texture.Sample(panel_sampler, i.uv); }
