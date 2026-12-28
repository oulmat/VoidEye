// VESPER / eye pack v1. A mechanical orrery where the pupil is an eclipse.
// No external textures, includes or libraries. Coordinates and timing match VoidEye.
cbuffer Frame : register(b0) {
    float4 screen, eye, motion, clock, color, effects, shape;
};
float4 VSMain(uint id:SV_VertexID):SV_Position {
    float2 v=float2((id<<1u)&2u,id&2u);
    return float4(v*float2(2,-2)+float2(-1,1),0,1);
}
float lineSDF(float d,float w,float a){return 1-smoothstep(w,w+a,abs(d));}
float hash2(float2 c) { return frac(52.9829189*frac(dot(c,float2(.06711056,.00583715)))); }
float orbit(float r,float angle,float radius,float wobble,float phase,float aa){
    return lineSDF(r-(radius+wobble*cos(angle*2+phase)),.0045,aa);
}
float4 PSMain(float4 sv:SV_Position):SV_Target {
    const float tau=6.2831853;
    float scale=max(min(screen.x,screen.y)*eye.z,2);
    float2 q=(sv.xy-eye.xy*screen.xy)/scale;
    // Keep inside built-in conservative scissor even on ultrawide + portrait screens.
    if(abs(q.x)>.62||abs(q.y)>.36||eye.w<.006) return float4(0,0,0,1);
    float blink=saturate(eye.w), a=max(1.2/scale,.0011);
    float glitch=saturate(clock.y*effects.z);
    q.x+=glitch*(.028+.047*shape.w)*(hash2(float2(floor(q.y*32),floor(clock.x*9)))-.5);
    float x=abs(q.x)/.56;
    float arch=saturate(1-x*x);
    float top=-.224*arch*blink+.055*(1-blink);
    float bottom=.196*arch*blink+.055*(1-blink);
    float lens=max(max(top-q.y,q.y-bottom),abs(q.x)-.56);
    float ringTop=lineSDF(q.y-top+.020*blink,.0025,a);
    float ringLow=lineSDF(q.y-bottom-.019*blink,.0025,a);
    float frame=(ringTop+ringLow)*(1-smoothstep(.86,1,x));
    if(lens>.007&&frame<.001)return float4(0,0,0,1);
    float inside=1-smoothstep(-a,a,lens);
    float2 p=q-float2(.214,.073)*clamp(motion.xy,-1,1);
    p*=1-.09*shape.w;
    p.y+=.004*shape.w*sin(clock.x*37+72*p.x);
    float r=length(p);
    float ang=atan2(p.y,p.x+1e-8),phase=1.36*sin(clock.x*.19)*abs(shape.y);
    float iris=1-smoothstep(.213-a,.213+a,r);
    float3 tint=saturate(color.rgb);
    float3 luminous=lerp(tint,float3(1,.95,.83),.47);
    float metric=lineSDF(frac((q.y+.22*q.x*q.x)*26+.1)-.5,.025,a*24);
    float meridian=lineSDF(frac((q.x+.9*q.y*q.y)*13)-.5,.028,a*13);
    float starCell=.020+.014*(1-saturate(effects.y));
    float2 cell=floor(q/starCell), suv=frac(q/starCell)-.5;
    float rnd=hash2(cell);
    float stars=step(.93,rnd)*(1-smoothstep(.03,.16,length(suv)));
    float light=.055+.20*(metric+meridian)+.85*stars;
    float disc=.06+.07*(1-r/.213);
    disc+=.82*orbit(r,ang,.178,.017,phase,a);
    disc+=.67*orbit(r,ang,.151,.014,-.8*phase+.68,a);
    float spokes=abs(frac(ang/tau*48+.5)-.5);
    disc+=.65*(1-smoothstep(.04,.12,spokes))*smoothstep(.185,.191,r);
    if(clock.w>.65) {
        float fil=lineSDF(frac((r+.005*cos(ang*3+phase))*51)-.5,.04,.095);
        disc+=.21*fil*smoothstep(.075,.105,r);
    }
    float slit=clamp(shape.x,0,1);
    float pupilR=.041+.104*clamp(motion.z,.05,.80);
    float2 pup=p/float2(lerp(1,.31,slit),lerp(1,1.20,slit));
    float eclipse=1-smoothstep(pupilR-a,pupilR+a,length(pup));
    disc+=.98*lineSDF(length(pup)-pupilR,.0028,a);
    disc*=1-eclipse*.99;
    float3 rgb=tint*lerp(light,disc,iris);
    // Single orbiting satellite; slows or freezes when deformation is disabled.
    float2 bead=float2(cos(phase+.66),sin(phase+.66))*.166;
    rgb+=luminous*(1-smoothstep(.003,.007+a,length(p-bead)))*iris;
    rgb+=tint*.38*lineSDF(r-.214,.003,a);
    float grain=lerp(1,.70+.30*hash2(floor(sv.xy/1.6)),saturate(effects.x));
    rgb=(rgb*inside+luminous*.44*frame)*grain;
    rgb*=1+.34*saturate(color.w);
    return float4(saturate(rgb*(1-.38*saturate(clock.z))),1);
}
