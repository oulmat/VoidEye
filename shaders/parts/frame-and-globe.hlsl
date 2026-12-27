// VoidEye | single-pass, texture-free D3D11 pixel engraving.
// The seven float4 slots are the public Rust ABI; no external includes at runtime.
#ifndef ART_DIRECTION
#define ART_DIRECTION 0   // 0: live engraving, 1: relief, 2: type blocks
#endif
cbuffer Frame : register(b0) {
    float4 screen; float4 eye; float4 frameMotion; float4 frameClock;
    float4 color; float4 effects; float4 frameShape;
};
// Per-invocation working values let Terminal replay the same optical helpers
// at detachment time. All other paths use the original b0 values.
static float4 motion=frameMotion, clock=frameClock, shape=frameShape;
// Portable look/depth helpers, duplicated into self-contained eye shaders.
// Frame b0 is deliberately unchanged. Missing/unbound b1 reads zero.
cbuffer LookParams : register(b1) {
    float4 material0, material1, material2, material3, geometry;
};
float idleLife() {
    return saturate(geometry.w)*(1-saturate(clock.z))*(1-.70*saturate(shape.w));
}
float pulseLife(float phase) {
    float t=clock.x;
    return idleLife()*(.65*sin(t*1.23+phase)+.35*sin(t*.71+2.1*phase));
}
// Inverse orthographic projection of a disk on the rotating front of a globe.
// Keep the original art's horizontal/vertical travel at the maximum gaze.
// All use the same local coordinates for iris, limbus, fibers and pupil.
float2 globeUV(float2 p, float2 travel, float radius) {
    float depth=saturate(geometry.x);
    float2 g=motion.xy/max(1,length(motion.xy));
    float2 limit=clamp(abs(geometry.yz),0,1.12);
    float2 ang=g*limit*depth;
    float sy,cy,sp,cp;
    sincos(ang.x,sy,cy); sincos(ang.y,sp,cp);
    float2 center=p-g*travel;
    // Near and far rim are foreshortened along two independent axes.
    float2 aligned;
    aligned.y=center.y/max(.4,cp);
    aligned.x=(center.x+sy*sp*aligned.y)/max(.4,cy);
    aligned/=max(radius,.001);
    // Mild perspective of the near rim of the tilted plane (bounded inverse).
    float skew=dot(aligned,float2(-sy,-cy*sp))*.135;
    return aligned/clamp(1+skew,.72,1.42);
}
float2 glassUV(float2 p, float2 travel, float radius) {
    // Surface highlight displaces half as much as the deeper disc.
    return (p-clamp(motion.xy,-1,1)*travel*(1-.51*saturate(geometry.x)))/max(radius,.001);
}
// Spherical globe projection for volumetric, co-rotating sclera texture & relief.
float2 scleraSphere(float2 sp, float radius, out float3 viewN) {
    float depth=saturate(geometry.x);
    float2 g=motion.xy/max(1,length(motion.xy));
    float2 limit=clamp(abs(geometry.yz),0,1.12);
    float2 ang=g*limit*depth;
    float2 u=sp/max(radius,.001);
    float r2=min(.94,dot(u,u));
    float3 N=normalize(float3(u.x,u.y,sqrt(max(.06,1-r2))));
    viewN=N;
    float sy,cy,sp_,cp_;
    sincos(ang.x,sy,cy); sincos(ang.y,sp_,cp_);
    float ox=N.x*cy-N.z*sy;
    float oz1=N.x*sy+N.z*cy;
    float oy=N.y*cp_-oz1*sp_;
    float oz=N.y*sp_+oz1*cp_;
    return float2(atan2(ox,max(.10,oz)),asin(clamp(oy,-.96,.96)))*radius;
}
