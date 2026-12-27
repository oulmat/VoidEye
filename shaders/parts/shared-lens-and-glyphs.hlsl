
// Five independent plates. Shared lens coordinates are local to the moving iris.
float groove(float h,float width,float aa) { return ink(abs(frac(h)-.5)-width,aa); }
float4 expose(float3 light,float lid) {
    return float4(saturate(light*(1-smoothstep(.76,.995,clock.z))),1);
}
float wrapHash(float k,float period) {
    float w=k-period*floor(k/max(period,1));
    return hashAngle(w+1.37);
}
float2 lens(float2 p, float2 travel, float radius) {
    float2 d=globeUV(p,travel,radius);
    float s=shape.w;
    d*=1-.078*s;
    d.x+=s*s*.018*sin(14*d.y+clock.x*32);
    d+=.010*pulseLife(.4)*float2(sin(6*d.y),cos(5*d.x));
    return d;
}
float2 lensCalm(float2 p, float2 travel, float radius) {
    float2 d=globeUV(p,travel,radius);
    d*=1-.078*shape.w;
    d+=.010*pulseLife(.4)*float2(sin(6*d.y),cos(5*d.x));
    return d;
}
float pupilMask(float2 d,float width,float height,float px) {
    float2 axes=lerp(width.xx,float2(.14*width+.027,height),shape.x);
    float2 q=d/max(axes,.001);
    return ink(length(q)+.31*shape.x*abs(q.y)-1,.012+px*5);
}
float2 pupilGlassUV(float2 disc,float2 glass,float2 offset) {
    float slit=saturate(shape.x);
    return lerp(disc,glass,.19*(1-.78*slit))+offset*float2(1-.80*slit,1-.26*slit);
}
float pupilSpark(float2 u,float hole,float radius,float phase,float px) {
    float slit=saturate(shape.x);
    float bright=saturate(.87+.16*pulseLife(phase)+.12*shape.w*sin(clock.x*17+phase));
    return hole*ink(length(u)-radius*(1-.42*slit),.011+px*2.6)*bright*(1-.42*slit);
}
float slitSpan(float2 d,float width,float height,float rimR) {
    float slit=saturate(shape.x);
    float2 axes=lerp(width.xx,float2(.14*width+.027,height),slit);
    float2 h=normalize(d+float2(1e-7,0));
    float2 rh=h/max(axes,.001);
    float bound=1/max(.1,length(rh)+.31*slit*abs(rh.y));
    return saturate((length(d)-bound)/max(.05,rimR-bound));
}
// Compact 3x5 glyph helper for Terminal outbound text streams (distinct from typeInk)
float termGlyph(float2 uv,float seed,float aa) {
    uint g=(uint)(h2(floor(uv)+seed*17.3)*11.999);
    uint bits=g==0?31599u:(g==1?29647u:(g==2?1488u:(g==3?1040u:(g==4?23530u:(g==5?31727u:(g==6?29263u:(g==7?11114u:(g==8?23290u:(g==9?4681u:(g==10?10922u:31207u))))))))));
    float2 m=frac(uv)*float2(4,6);
    uint2 c=(uint2)floor(m);
    float on=(c.x<3&&c.y<5)?float((bits>>(c.y*3u+c.x))&1u):0.;
    float2 f=abs(frac(m)-.5);
    return on*(1-smoothstep(.34,.50+aa,max(f.x,f.y)));
}
