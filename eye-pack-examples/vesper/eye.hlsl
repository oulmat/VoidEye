// VESPER / eye pack v1. A mechanical orrery where the pupil is an eclipse.
// No external textures, includes or libraries. Coordinates and timing match VoidEye.
cbuffer Frame : register(b0) {
    float4 screen, eye, motion, clock, color, effects, shape;
};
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
float lookHash(float2 c) { return frac(52.9829189*frac(dot(c,float2(.06711056,.00583715)))); }
float lookRamp(float d,float aa) { return 1-smoothstep(-aa,aa,d); }
float lookTone(float3 c) { return saturate(max(c.r,max(c.g,c.b))*.72+dot(c,float3(.2126,.7152,.0722))*.28); }
float lookGlyph(float2 f,float tone,float aa) {
    // Density-ordered 3x5 glyphs: . : - + = * # @. Never sample a global atlas.
    uint n=(uint)min(7,floor(saturate(tone)*8));
    uint glyph=n==0?8192u:(n==1?1040u:(n==2?448u:(n==3?1488u:(n==4?1386u:(n==5?10922u:(n==6?12255u:32767u))))));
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
    if(mode==1) return lerp(.28,lookGlyph(f,strength,aa),1-smoothstep(.085,.29,aa));
    if(mode==2) {
        float2 k=f*float2(2,4);
        uint2 ij=(uint2)floor(k);
        uint rank=(ij.y*5u+ij.x*3u)%8u;
        float on=smoothstep(float(rank)/8-.07,float(rank)/8+.08,strength);
        float dotR=lerp(.16,.42,stroke);
        float mark=lookRamp(length(frac(k)-.5)-dotR,max(.03,aa*3.1));
        return lerp(strength*.53,on*mark,1-smoothstep(.11,.29,aa));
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
    masks.x *= (1-saturate(masks.w));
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
// An explicit material replaces the authored screen print in selected regions;
// accent-only preserves its original typographic texture. Do not double-grid.
float authoredPatternWeight(float4 masks,float glint) {
    if(material0.x<.5) return 1;
    uint bits=(uint)round(clamp(material3.z,0,31));
    float4 selected=float4((bits&1u)!=0u?1.:0.,(bits&2u)!=0u?1.:0.,(bits&4u)!=0u?1.:0.,(bits&8u)!=0u?1.:0.);
    masks.x*=1-saturate(masks.w);
    float coverage=saturate(dot(saturate(masks),selected));
    coverage=lerp(coverage,(bits&16u)!=0u?1.:0.,saturate(glint));
    return 1-.86*coverage*saturate(material1.w);
}
float4 VSMain(uint id:SV_VertexID):SV_Position {
    float2 v=float2((id<<1u)&2u,id&2u);
    return float4(v*float2(2,-2)+float2(-1,1),0,1);
}
float lineSDF(float d,float w,float a){return 1-smoothstep(w,w+a,abs(d));}
float hash2(float2 c) { return frac(52.9829189*frac(dot(c,float2(.06711056,.00583715)))); }
float orbit(float r,float angle,float radius,float wobble,float phase,float aa){
    return lineSDF(r-(radius+wobble*cos(angle*2+phase)),.0040,aa);
}
float4 PSMain(float4 sv:SV_Position):SV_Target {
    const float tau=6.2831853;
    float scale=max(min(screen.x,screen.y)*eye.z,2);
    float2 q=(sv.xy-eye.xy*screen.xy)/scale;
    if(abs(q.x)>.62||abs(q.y)>.36||eye.w<.006||clock.z>=.995) return float4(0,0,0,1);
    float blink=saturate(eye.w), a=max(1.1/scale,.0009);
    float stress=saturate(shape.w);
    float glitch=saturate(clock.y*effects.z);
    if(glitch>.001) {
        q.x+=glitch*(.026+.046*stress)*(hash2(float2(floor(q.y*36),floor(clock.x*10)))-.5);
    }
    float x=abs(q.x)/.565;
    float arch=saturate(1-x*x);
    // Stationary full bezel contour; thick mechanical shutters sweep down on blink
    float fullTop=-.228*arch;
    float fullBot=.200*arch;
    float top=lerp(.052,fullTop,pow(blink,1.06));
    float bottom=lerp(.052,fullBot,smoothstep(.0,.86,blink));
    float lens=max(max(top-q.y,q.y-bottom),abs(q.x)-.565);
    float fullLens=max(max(fullTop-q.y,q.y-fullBot),abs(q.x)-.565);
    // Outer chamfered brass/bronze housing bezel
    float ringTop=lineSDF(q.y-fullTop+.017,.0034,a);
    float ringLow=lineSDF(q.y-fullBot-.016,.0034,a);
    float bezelBevel=(ringTop+ringLow)*(1-smoothstep(.88,1.0,x));
    float outerLip=lineSDF(q.y-fullTop+.006,.0016,a)+lineSDF(q.y-fullBot-.006,.0016,a);
    float frame=saturate(bezelBevel+.55*outerLip*(1-smoothstep(.88,1.0,x)));
    if(lens>.009&&frame<.001&&fullLens>.009) return float4(0,0,0,1);
    float inside=1-smoothstep(-a,a,lens);
    float life=idleLife();
    float motionGate=saturate(abs(shape.y)+life+stress);
    float t=clock.x*step(.0001,motionGate);
    float phase=1.36*sin(t*.19)*abs(shape.y)*(.24+.76*life);
    float3 tint=saturate(color.rgb);
    float3 brass=lerp(tint,float3(1.0,.91,.72),.62);
    float3 darkMetal=tint*float3(.26,.16,.14);
    float3 luminous=lerp(tint,float3(1,.96,.86),.62);
    float4 regions=0;
    float glintRegion=0;
    float2 surface=q;
    float3 rgb=0;
    if(lens>.001) {
        // Mechanical iris-shutter eyelids during partial blink
        float shutter=(1-smoothstep(-a,a,fullLens))*smoothstep(.0,.06,blink)*(1-smoothstep(.88,1,blink));
        if(shutter>.001) {
            float rib=lineSDF(frac((q.y-top)*28)-.5,.08,a*20);
            float seam=lineSDF(q.y-top,.0028,a);
            float3 plate=darkMetal*(.42+.35*rib)+brass*.38*seam;
            rgb=plate*shutter;
            regions.z=shutter;
        }
        rgb+=lerp(tint,brass,.45)*.52*frame;
        regions.z=saturate(regions.z+frame);
    } else {
        float2 irisTravel=float2(.220,.076);
        float irisRef=.218;
        float2 p=globeUV(q,irisTravel,irisRef)*irisRef;
        p*=1-.082*stress;
        p.y+=.003*stress*sin(t*37+72*p.x);
        float r=length(p), ang=atan2(p.y,p.x+1e-7);
        float outerR=.218+.003*pulseLife(.9)+.005*stress;
        float iris=1-smoothstep(outerR-a,outerR+a,r);
        // Recessed curved observatory-dome sclera (slower co-rotation than astrolabe)
        float2 sUV=globeUV(q,irisTravel*.42,1.);
        float2 dNorm=q*float2(1.45,2.25);
        float nz=sqrt(saturate(1-dot(dNorm,dNorm)));
        float domeLight=saturate(dot(float3(dNorm,nz),float3(-.25,-.28,.93)));
        float metric=lineSDF(frac((sUV.y+.24*sUV.x*sUV.x)*22+.1)-.5,.018,a*18);
        float meridian=lineSDF(frac((sUV.x+.85*sUV.y*sUV.y)*11)-.5,.022,a*11);
        float subGrid=0;
        [branch] if(clock.w>.60) {
            subGrid=.42*lineSDF(frac((sUV.y+.24*sUV.x*sUV.x)*44)-.5,.012,a*36)+.42*lineSDF(frac((sUV.x+.85*sUV.y*sUV.y)*22)-.5,.012,a*22);
        }
        float starCell=.019+.012*(1-saturate(effects.y));
        float2 cell=floor(sUV/starCell), suv=frac(sUV/starCell)-.5;
        float rnd=hash2(cell);
        float stars=step(.92,rnd)*(1-smoothstep(.02,.15,length(suv)))*(.45+.55*sin(t*1.9+rnd*42));
        float lidAO=smoothstep(.002,.085,-lens);
        float limbAO=1-.48*exp2(-20*max(0,r-outerR));
        float3 sclera=lerp(darkMetal*.28,tint*(.28+.34*metric+.30*meridian+.20*subGrid),domeLight*.72+.28)*lidAO*limbAO;
        sclera+=brass*.65*stars*lidAO;
        // Multi-tiered beveled mechanical astrolabe iris
        float bezelRing=lineSDF(r-outerR+.006,.0065,a);
        float bevelLight=.74+.36*saturate(.52-2.8*p.x-1.8*p.y);
        // Counter-rotating precision toothed gear ring
        float gearAng=ang+phase*.55;
        float toothCount=48.;
        float gearTooth=smoothstep(.35,.55,abs(frac(gearAng/tau*toothCount)-.5))*smoothstep(.168,.172,r)*(1-smoothstep(.184,.188,r));
        float gearRing=lineSDF(r-.174,.0055,a)+gearTooth*.78;
        // Azimuth vernier scale
        float tickMaj=lineSDF(frac(ang/tau*12+.5)-.5,.025,a*12)*smoothstep(.190,.194,r)*(1-smoothstep(.212,.215,r));
        float tickMin=lineSDF(frac(ang/tau*60+.5)-.5,.06,a*30)*smoothstep(.198,.200,r)*(1-smoothstep(.210,.212,r));
        // Inner counter-rotating astrolabe orbits with recessed drop shadows
        float o1=orbit(r,ang,.156,.013,phase,a);
        float o1Sh=orbit(r,ang,.152,.013,phase,a*3.5)*.45;
        float o2=orbit(r,ang,.134,.010,-.85*phase+.7,a);
        float spokes=1-smoothstep(.03,.10,abs(frac((ang-phase*.2)/tau*24+.5)-.5));
        float innerRing=lineSDF(r-.112,.0032,a);
        float fil=0;
        [branch] if(clock.w>.66) {
            fil=lineSDF(frac((r+.004*cos(ang*4+phase))*56)-.5,.035,.09)*smoothstep(.075,.11,r)*(1-smoothstep(.185,.192,r));
        }
        // Overlapping curved mechanical iris diaphragm blades that pivot as pupil closes/slits!
        float slit=clamp(shape.x,0,1);
        float pupilR=.040+.115*clamp(motion.z,.05,.82);
        float2 pup=p/float2(lerp(1,.30,slit),lerp(1,1.20,slit));
        float pDist=length(pup);
        float eclipse=1-smoothstep(pupilR-a,pupilR+a,pDist);
        float blades=8.;
        float bAng=atan2(pup.y,pup.x+1e-7)+phase*.15;
        float bIdx=floor((bAng/tau+.5)*blades);
        float bSeam=lineSDF(frac(bAng/tau*blades+.55*log(max(pDist,.015)))-.5,.022,.050);
        float bShade=.52+.36*frac(bIdx*.37)+.30*saturate(1-(pDist-pupilR)*8);
        float diaphragmZone=smoothstep(pupilR,pupilR+.004,pDist)*(1-smoothstep(.110,.118,r));
        float3 bladeCol=lerp(darkMetal*1.15,brass*.52,.44)*bShade*(1-.68*bSeam)+brass*.42*bSeam;
        // Independent front parallax orbital rail + jewel satellite
        float2 rail=lerp(p,glassUV(q,irisTravel,irisRef)*irisRef,.32*saturate(geometry.x));
        float railAng=atan2(rail.y,rail.x+1e-8), railR=length(rail);
        float railTick=1-smoothstep(.15,.26,abs(frac(railAng/tau*24)-.5));
        float frontTrack=orbit(railR,railAng,.182,.014,phase,a)*(.42+.58*railTick);
        float2 bead=float2(cos(phase+.66),sin(phase+.66))*.182;
        float sat=1-smoothstep(.003,.0075+a,length(rail-bead));
        // Build composite metallic iris
        float3 discCol=darkMetal*(.28+.24*(1-r/outerR));
        discCol=lerp(discCol,bladeCol,diaphragmZone);
        discCol*=1-o1Sh*.55;
        discCol+=brass*(.78*gearRing+.62*tickMaj+.32*tickMin+.52*o1+.44*bezelRing);
        discCol+=tint*(.62*o2+.42*innerRing+.34*spokes*smoothstep(.184,.192,r)+.18*fil);
        discCol*=bevelLight;
        // Crisp glowing pupil aperture ring
        discCol+=brass*.95*lineSDF(pDist-pupilR,.0026,a);
        discCol*=1-eclipse*.992;
        // Front parallax rail & jewel satellite sit above the iris
        discCol+=luminous*(.42*frontTrack+.95*sat)*(1-eclipse*.8);
        // Optional dual counter-orbiting ruby indicator on Cand B
        float2 bead2=float2(cos(-phase*1.2-1.4),sin(-phase*1.2-1.4))*.134; float sat2=1-smoothstep(.002,.0055+a,length(p-bead2)); discCol+=tint*1.25*sat2*(1-eclipse);
        // Convex observatory-glass dome specular reflection + thin rim caustic (glassUV)
        float2 gUV=glassUV(q,irisTravel,irisRef);
        float domeArc=exp2(-62*abs(length(gUV*float2(1.02,1))-.78))*smoothstep(.18,.65,-gUV.y)*smoothstep(-.35,.22,-gUV.x);
        float2 lag=motion.xy*float2(.20,.27)+.025*float2(pulseLife(.8),pulseLife(1.8));
        float2 glare=pup/max(pupilR,.001)+float2(.32,.30)+lag;
        float spec=exp2(-40*dot(glare*float2(.88,1.12),glare*float2(.88,1.12)))*eclipse;
        float ghost=exp2(-95*dot(pup-float2(.24,.34)+lag*.58,pup-float2(.24,.34)+lag*.58))*eclipse*.45;
        float3 glassWhite=lerp(luminous,float3(.96,.98,1.0),.55);
        discCol+=glassWhite*(spec*1.18+.62*ghost+.38*domeArc*(1-eclipse));
        rgb=lerp(sclera,discCol,iris)*inside;
        rgb+=lerp(tint,brass,.45)*.52*frame;
        surface=lerp(sUV,p,iris);
        regions=float4(iris*(1-eclipse)*inside,(1-iris)*inside,saturate(frame),
                       iris*lineSDF(pDist-pupilR,.008,a)*inside);
        glintRegion=saturate(sat+spec+ghost+.30*domeArc)*inside;
    }
    float grain=lerp(1,.74+.26*hash2(floor(sv.xy/1.6)),saturate(effects.x));
    rgb*=lerp(1,grain,authoredPatternWeight(regions,glintRegion));
    rgb*=1+.28*saturate(color.w);
    rgb=finishMaterial(rgb,q,surface,a,regions,glintRegion);
    float sleepFade=1-smoothstep(.76,.995,clock.z);
    return float4(saturate(rgb*sleepFade),1);
}
