// Minimal original ABI 1 pack. Works in SM5 on Windows, or prepare with DXC for Linux.
cbuffer Frame : register(b0) { float4 screen, eye, motion, clock, color, effects, shape; };
float4 VSMain(uint id : SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2,-2) + float2(-1,1), 0, 1);
}
float4 PSMain(float4 pos : SV_Position) : SV_Target {
    float scale = max(2.0,min(screen.x, screen.y)*eye.z);
    float2 p = (pos.xy-screen.xy*eye.xy)/scale;
    float lid = saturate(1.0 - abs(p.x)*2.1);
    float aperture = lid*lid*0.28*saturate(eye.w);
    float mask = smoothstep(0.0,0.008,aperture-abs(p.y));
    float2 q = p - 0.11*motion.xy;
    float r = length(q);
    float pulse = 0.65 + 0.35*sin(30.0*r-clock.x*1.6);
    float3 ink = float3(0.026,0.22,0.25)*pulse;
    float3 iris = float3(0.15,0.96,0.82)*exp(-45.0*abs(r-0.114));
    float pupil = smoothstep(0.028+0.012*motion.z,0.055+0.012*motion.z,r);
    return float4(mask*pupil*(ink+iris)*(1.0-saturate(clock.z)),1);
}
