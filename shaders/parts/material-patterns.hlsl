float lookHash(float2 c) { return frac(52.9829189*frac(dot(c,float2(.06711056,.00583715)))); }
float lookRamp(float d,float aa) { return 1-smoothstep(-aa,aa,d); }
float lookTone(float3 c) { return saturate(max(c.r,max(c.g,c.b))*.72+dot(c,float3(.2126,.7152,.0722))*.28); }
float lookGlyph(float2 f,float tone,float aa,float seed) {
    // Density-ordered 3x5 glyphs: . : - + = * # @. Never sample a global atlas.
    uint n=(uint)min(7,floor(saturate(tone)*8));
    uint denseGlyph=seed<.35?29679u:(seed<.68?31599u:24445u);
    uint glyph=n==0?8192u:(n==1?1040u:(n==2?448u:(n==3?1488u:(n==4?3640u:(n==5?21973u:(n==6?24445u:denseGlyph))))));
    float2 u=f*float2(4,6);
    uint2 c=(uint2)floor(u);
    uint index=min(c.y*3u+c.x,14u); float mark=float((glyph>>index)&1u)*((c.x<3&&c.y<5)?1.:0.);
    float2 k=abs(frac(u)-.5);
    float edge=max(k.x,k.y)-lerp(.30,.49,saturate(material1.x));
    return mark*lookRamp(edge,max(.035,aa*4.5));
}
// Uses the same screen-space footprint as uv. Pattern cells must resolve at least
// two physical pixels; a mean coverage fallback prevents moire at steep grazing angles.
float lookPattern(int mode,float2 uv,float tone,float aa) {
    float density=saturate(material0.w);
    float stroke=saturate(material1.x);
    float2 f=frac(uv);
    float h=lookHash(floor(uv));
    float strength=saturate(tone*(.45+.90*density));
    if(mode==1) return lerp(.28,lookGlyph(f,strength,aa,h),1-smoothstep(.085,.29,aa));
    if(mode==2) {
        float2 k=clamp((f-.075)/.85,0,.99999)*float2(2,4);
        uint2 ij=(uint2)floor(k);
        uint rank=(ij.y*5u+ij.x*3u)%8u;
        float on=smoothstep(float(rank)/8-.07,float(rank)/8+.08,strength);
        float dotR=lerp(.16,.42,stroke);
        float mark=lookRamp(length(frac(k)-.5)-dotR,max(.03,aa*3.1));
        float cellMargin=lookRamp(max(abs(f.x-.5),abs(f.y-.5))-.445,aa*.55);
        return lerp(strength*.53,on*mark*cellMargin,1-smoothstep(.11,.29,aa));
    }
    if(mode==3 || mode==7) {
        float radius=mode==7?lerp(.04,.47,sqrt(strength)) : lerp(.16,.44,stroke);
        float occupancy=mode==7?1.:smoothstep(h*.88-.09,h*.88+.09,strength);
        return lerp(strength*.58,occupancy*lookRamp(length(f-.5)-radius,max(.025,aa)),1-smoothstep(.17,.44,aa));
    }
    if(mode==4 || mode==5 || mode==9) {
        float w=lerp(.05,.43,stroke) * (.44+.82*strength);
        float h1=lookRamp(abs(f.y-.5)-w,aa);
        float h2=lookRamp(abs(f.x-.5)-w*.68,aa)*smoothstep(.10,.48,strength);
        float lineMask=mode==5?max(h1,h2):h1;
        if(mode==9) lineMask=lerp(.08,1.0,lookRamp(abs(frac(uv.y*2.35)-.5)-lerp(.14,.37,stroke),aa*2.35));
        return lerp(w*2,lineMask,1-smoothstep(.18,.45,aa));
    }
    if(mode==6) {
        float pad=lerp(.17,.035,stroke);
        float stencil=lookRamp(max(abs(f.x-.5),abs(f.y-.5))-(.5-pad),aa);
        float quant=floor(strength*6+.5)/6;
        return lerp(quant,stencil*(.4+.6*quant),1-smoothstep(.19,.42,aa));
    }
    if(mode==8) {
        float contour=lookRamp(abs(frac(strength*7+.09*sin(uv.x*1.2))-.5)-lerp(.055,.28,stroke),max(aa*.7,.04));
        return lerp(strength*.46,contour,1-smoothstep(.16,.4,aa));
    }
    return 1;
}
float3 finishMaterial(float3 col,float2 screenUV,float2 surfaceUV,float pixel,float4 masks,float glint) {
    int mode=(int)round(clamp(material0.x,0,9)), accent=(int)round(clamp(material0.y,0,9));
    if((mode==0&&accent==0)||material1.w<=.001) return col;
    float tone=lookTone(col);
    if(tone<.003) return col; // preserve the true pupil hole and exterior
    uint bits=(uint)round(clamp(material3.z,0,31));
    float4 selected=float4((bits&1u)!=0u?1.:0.,(bits&2u)!=0u?1.:0.,(bits&4u)!=0u?1.:0.,(bits&8u)!=0u?1.:0.);
    float region=saturate(dot(saturate(masks),selected));
    // Reflections sit on the cornea, not in the tissue; their pattern is opt-in.
    region=lerp(region,(bits&16u)!=0u?1.:0.,saturate(glint));
    if(region<=.001) return col;
    float s,c; sincos(material1.y,s,c);
    float pitch=max(2.4,clamp(material0.z,2.,48.)*min(screen.x,screen.y)/1080.)*max(pixel,.000001);
    float2 base=lerp(screenUV,surfaceUV,saturate(material3.y))/pitch;
    float2 uv=float2(c*base.x+s*base.y,-s*base.x+c*base.y);
    // Drift is continuous, stable in the chosen coordinate frame.
    uv+=saturate(material3.x)*.18*float2(sin(clock.x*.47),cos(clock.x*.32));
    float aa=clamp(pixel/pitch*.76,.015,.42);
    // Rectangular typesetting/Braille cells.
    float2 typed=uv/float2(1.55,2.50);
    float2 o=(mode==1||mode==2)?typed:uv;
    float gain=clamp(material1.z,.25,3.);
    float lum=saturate((tone-.5)*gain+.5);
    float pattern=1.;
    [branch] if(mode!=0) pattern=lookPattern(mode,o,lum,(mode==1||mode==2)?aa*.65:aa);
    if(accent!=0 && accent!=mode && clock.w>.52) {
        float2 v=(accent==1||accent==2)?typed:uv;
        float a=lookPattern(accent,v+float2(.37,.13),lum,(accent==1||accent==2)?aa*.65:aa);
        pattern=mode==0?lerp(1, .20+a*.80,.56):lerp(pattern,max(.27*pattern,a*.83),.31);
    }
    float3 pigment=lerp(col,material2.rgb*tone,saturate(material2.w));
    // Ink in bright areas stays bright, shadows keep their topology, pattern cannot
    // manufacture light on the black exterior. The native mode never touches art.
    float3 stylized= pigment*(.20+1.12*pattern)*lerp(.82,1.20,saturate(gain*.5));
    return lerp(col,stylized,region*saturate(material1.w));
}
