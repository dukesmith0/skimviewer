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
    uint2 hovered;                 // instance ID, and face, or edge (top bit), or all bits for the whole body
    float4 floor_lines[2];         // cell at the top left pixel, cells per pixel right and down, cells until it has faded
    float4 cut;                    // what is above this plane is cut away: its normal, and its distance from the scene's center
    float4 accent, grid, edge;     // colors
    float4 cut_paint;              // of all cuts, or without alpha that of each body
    uint outlined;                 // what is highlighted has the accent's color and thick lines around it, and is not only tinted
    uint flat_faces;               // the normal of a triangle is that of its first corner
    float beside;                  // what is nearer to the plane than this lies in it, in mm
    float outward;                 // -1 if all triangles of an STL are the wrong way round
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
StructuredBuffer<uint3> segments : register(t4);     // first of its two points, edge, and where the flat faces beside it look

struct Cap {                       // a rectangle that covers a body's cut
    float3 corner; uint color;
    float3 across; uint id;
    float3 up; uint highlighted;
    float spacing;                 // of the hatching, in mm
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

// What a click would take is only tinted, to look different from what is selected.
float3 tinted(float3 color, uint instance, uint element) {
    return instance == hovered.x && (hovered.y == element || hovered.y == 0xffffffff) ? lerp(color, accent.rgb, 0.6) : color;
}

// A little darker than what the mouse is on. Only the accent's color, because a mix of red and teal would be gray.
float3 chosen(float3 color) {
    static const float3 bright = float3(0.21, 0.72, 0.07);
    float darker = 0.75 * dot(lerp(color, accent.rgb, 0.6), bright) / max(dot(accent.rgb, bright), 1e-3);
    return outlined ? accent.rgb : saturate(accent.rgb * darker);
}

float3 place(Instance i, float3 p) {
    return float3(dot(i.row0, float4(p, 1)), dot(i.row1, float4(p, 1)), dot(i.row2, float4(p, 1)));
}

struct Surface {
    float4 position : SV_Position;
    float3 normal : NORMAL;
    nointerpolation float3 first : FIRST; // the normal of the first corner
    nointerpolation float4 color : COLOR;
    nointerpolation uint2 id : ID;
    nointerpolation float lean : LEAN;    // of the first corner
    float kept : SV_ClipDistance;
};

// From 1 for what faces the side that is cut away to -1 for what faces the other one.
float lean(float3 normal) { return outward * dot(cut.xyz, normal) * rsqrt(max(dot(normal, normal), 1e-30)); }

// Each surface is moved by `beside` times its lean. So one that lies in the plane stays if material is behind it, and goes
// if it belongs to what is cut away. Walls end at the plane.
float kept(float3 p, float lean) { return cut.w - dot(cut.xyz, p) + beside * lean; }

Surface surface_vs(float3 position : POSITION, float3 normal : NORMAL, uint face : FACE, uint index : INSTANCE) {
    Instance i = instances[index];
    Surface o;
    float3 at = place(i, position);
    o.position = mul(clip, float4(at, 1));
    float3 n = float3(dot(i.row0.xyz, normal), dot(i.row1.xyz, normal), dot(i.row2.xyz, normal));
    o.normal = o.first = mul((float3x3)view, n);
    o.lean = lean(n);
    o.kept = kept(at, flat_faces ? 1 : o.lean); // the other corners of an STL's triangle may have the normal of another one
    uint own = (i.state & 8) ? 0 : face_colors[i.first_face + face];
    float4 color = unpack(own ? own : i.color);
    bool highlighted = (i.state & 1) || ((i.state & 2) && listed(i.id, face));
    float3 paint = to_linear(color.rgb);
    o.color = highlighted ? float4(chosen(paint), 1) : float4(tinted(paint, i.id, face), color.a);
    o.id = uint2(i.id, face) + 1;
    if ((pass_kind == 1 && !highlighted) || (pass_kind == 2 && highlighted)) o.position = float4(outside, outside, outside, 1);
    return o;
}

float3 facing(Surface i) { return flat_faces ? i.first : i.normal; }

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

float4 surface_ps(Surface i) : SV_Target { return float4(light(i.color.rgb, facing(i)), 1); }

uint2 id_ps(Surface i) : SV_Target { return i.id; }

// How much a surface hides. More where it is seen from the side, as there is more of it on the way.
float seen_through(Surface i) { return i.color.a * lerp(0.55, 0.16, sqrt(abs(normalize(facing(i)).z))) * veil; }

float4 ghost_ps(Surface i) : SV_Target { return float4(light(i.color.rgb, facing(i)), seen_through(i)); }

// With a section, for an STL. Not for all, because the card is slower if a surface can have holes.
void trim(Surface i) { if (i.kept + beside * (i.lean - 1) < 0) discard; }
float4 mesh_surface_ps(Surface i) : SV_Target { trim(i); return surface_ps(i); }
uint2 mesh_id_ps(Surface i) : SV_Target { trim(i); return id_ps(i); }
float4 mesh_ghost_ps(Surface i) : SV_Target { trim(i); return ghost_ps(i); }

// Weighted blended transparency (McGuire and Bavoil 2013): any number of layers in any order.
struct Layers { float4 sum : SV_Target0; float hidden : SV_Target1; };

Layers layers_ps(Surface i) {
    float alpha = seen_through(i);
    float weight = alpha * clamp(300 * pow(1 - i.position.z, 3), 0.01, 300);
    Layers o;
    o.sum = float4(light(i.color.rgb, facing(i)) * alpha, alpha) * weight;
    o.hidden = alpha;
    return o;
}

Layers mesh_layers_ps(Surface i) { trim(i); return layers_ps(i); }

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
    nointerpolation float lean : LEAN;
    float all : SV_CullDistance;      // triangles that are cut away as a whole
};

Inside inside_vs(float3 position : POSITION, float3 normal : NORMAL, uint face : FACE, uint index : INSTANCE) {
    Instance i = instances[index];
    float3 at = place(i, position);
    Inside o;
    o.position = mul(clip, float4(at, 1));
    o.kept = o.all = kept(at, 1);
    o.lean = lean(float3(dot(i.row0.xyz, normal), dot(i.row1.xyz, normal), dot(i.row2.xyz, normal)));
    return o;
}

void inside_ps(Inside i) { if (i.kept + beside * (i.lean - 1) < 0) discard; }

struct CapPoint {
    float4 position : SV_Position;
    float2 at : PLANE;                // in mm, along the plane
    nointerpolation float3 color : COLOR;
    nointerpolation uint id : ID;
    nointerpolation float spacing : SPACING;
};

CapPoint cap_vs(uint v : SV_VertexID, uint index : INSTANCE) {
    Cap c = caps[index];
    static const uint corners[6] = {0, 1, 2, 2, 1, 3};
    uint corner = corners[v];
    CapPoint o;
    float3 at = c.corner + c.across * (corner & 1) + c.up * (corner >> 1);
    o.position = mul(clip, float4(at, 1));
    o.at = float2(dot(at, normalize(c.across)), dot(at, normalize(c.up)));
    float3 paint = cut_paint.a ? cut_paint.rgb : to_linear(unpack(c.color).rgb);
    o.color = c.highlighted ? chosen(paint) : tinted(paint, c.id, 0xffffffff);
    o.id = c.id;
    o.spacing = c.spacing;
    return o;
}

// Hatched, as in a drawing. Neighbours differ in direction and distance of the lines, which belong to the part: they move
// with it and grow with it.
float4 cap_ps(CapPoint i) : SV_Target {
    float3 color = light(i.color, mul((float3x3)view, cut.xyz));
    float point_size = edge_width / 1.3;
    float along = (i.id & 1) ? i.at.x + i.at.y : i.at.x - i.at.y;
    float pixel = max(length(float2(ddx(along), ddy(along))), 1e-9);
    float away = abs(frac(along / i.spacing + 0.5) - 0.5) * i.spacing / pixel;
    float ink = saturate(point_size * 0.5 + 0.5 - away) * 0.55;
    ink *= saturate(i.spacing / pixel / point_size / 1.5 - 1); // from far away or almost from the side, they would run into each other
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
    uint3 segment = segments[i.first_segment + v / 6];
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
    bool aimed = i.id == hovered.x && (segment.y | 0x80000000) == hovered.y;
    bool meant = aimed || ((i.state & 4) && listed(i.id, segment.y | 0x80000000));
    bool outline = outlined && ((i.state & 1) || ((i.state & 4) && listed(i.id, segment.y | 0x40000000)));
    bool highlighted = meant || outline;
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
    // One that lies in the plane goes together with the faces beside it.
    float3 look = (int3(segment.z << 22, segment.z << 12, segment.z << 2) >> 22) / 511.0;
    look = float3(dot(i.row0.xyz, look), dot(i.row1.xyz, look), dot(i.row2.xyz, look));
    o.kept = kept((corner & 1) ? to : from, lean(look) < -0.01 ? -1 : 1);
    // Edges of parts only a few pixels across would cover them completely.
    float fade = saturate((i.size * pixels_per_mm - 8) / 40);
    o.color = meant ? accent : float4(edge.rgb, (outline ? 1 : edge_strength) * fade);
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
