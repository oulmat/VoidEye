
float4 VSMain(uint id: SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2,-2) + float2(-1,1), 0, 1);
}
// Optional GPU constant buffer b2 carrying detached eye fragments
// for Terminal (exact ASCII eye cells) and Corrupted (source-coupled eye tiles).
// Bound only for built-in classic shader; unbound/zeroed reads harmlessly as 0.
cbuffer ParticleBuffer : register(b2) {
    float4 particleMeta;   // x=active count, y=envelope, z=preset tag (2=Term,4=Corrupt), w=pitch
    float4 particleBounds; // min_x, min_y, max_x, max_y in eye p-space (q / 0.56)
    float4 particleSlots[1408]; // pos.xy, origin.xy; Terminal: pitch, lag, glitch, age
    float4 particleBirth[1408]; // gaze.xy, pupil, time; slit, flex, stress, openness
    uint4 tileHeads[512];       // 64 x 32, flying in low bits, peeling in high bits
    uint4 tileLinks[704];
};
// All geometry is in isotropic coordinates. D3D's viewport origin is top left.
float h2(float2 p) {
    float3 a = frac(float3(p.xyx)*float3(.1031,.1030,.0973));
    a += dot(a,a.yzx+33.33);
    return frac((a.x+a.y)*a.z);
}
float n2(float2 p) {
    float2 i=floor(p), f=frac(p); f=f*f*(3-2*f);
    return lerp(lerp(h2(i),h2(i+float2(1,0)),f.x),
                lerp(h2(i+float2(0,1)),h2(i+1),f.x),f.y);
}
float ink(float dist,float edge) { return 1-smoothstep(-edge,edge,dist); }
float hashAngle(float k) { return h2(float2(k,11.73)); }
// A 3x5 set of hand-drawn bitmask glyphs: colon, slash, plus, E, zero, dot.
// No texture, font atlas or Unicode shaping; antialiased cells disappear at small viewport sizes.
float typeInk(float2 p, float pitch, float px, bool binary) {
    float2 g=p/float2(pitch,pitch*1.50);
    float2 tile=floor(g), uv=frac(g);
    uint glyph=(uint)(h2(tile)*5.999);
    uint bitfield=glyph==0?1040u:(glyph==1?4681u:(glyph==2?1488u:(glyph==3?29647u:(glyph==4?31599u:1024u))));
    // Stable random 0/1 per detached cell, using the same 3x5 grid.
    if(binary) bitfield=glyph<3u?31599u:29850u;
    float2 m=uv*float2(4,6);
    uint2 c=(uint2)floor(m); float2 f=abs(frac(m)-.5);
    float pixelInk=(c.x<3&&c.y<5)?float((bitfield>>(c.y*3+c.x))&1u):0;
    return pixelInk*(1-smoothstep(.35,.52,max(f.x,f.y)))*saturate(pitch/max(px,.0001)*.5);
}
float typeInk(float2 p,float pitch,float px) {
    return typeInk(p,pitch,px,false);
}
