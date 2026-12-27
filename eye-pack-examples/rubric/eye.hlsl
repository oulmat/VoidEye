// RUBRIC | a white broadside, revolving vermilion sun and broken type.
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
    float coverage=saturate(dot(saturate(masks),selected));
    coverage=lerp(coverage,(bits&16u)!=0u?1.:0.,saturate(glint));
    return 1-.86*coverage*saturate(material1.w);
}
float4 VSMain(uint id:SV_VertexID):SV_Position {
    float2 v=float2((id<<1u)&2u,id&2u);
    return float4(v*float2(2,-2)+float2(-1,1),0,1);
}
float hash(float2 p) {
    float3 t=frac(p.xyx*float3(.1031,.1030,.0973));
    t+=dot(t,t.yzx+33.33);
    return frac((t.x+t.y)*t.z);
}
float wash(float2 p) {
    float2 i=floor(p), f=frac(p);
    f=f*f*(3-2*f);
    return lerp(lerp(hash(i),hash(i+float2(1,0)),f.x),
                lerp(hash(i+float2(0,1)),hash(i+1),f.x),f.y);
}
float ink(float d,float aa) { return 1-smoothstep(-aa,aa,d); }
float type(float2 uv,float seed,float detail) {
    uint bits=seed<.18?31599u:seed<.33?23530u:seed<.55?29647u:seed<.72?23290u:seed<.89?31727u:11114u;
    float2 m=uv*float2(4,6);
    uint2 c=(uint2)m;
    float mark=(c.x<3&&c.y<5)?float((bits>>(c.y*3+c.x))&1u):0;
    float2 f=abs(frac(m)-.5);
    return lerp(.44,mark*ink(max(f.x,f.y)-.46,.12),detail);
}
float4 PSMain(float4 sv:SV_Position):SV_Target {
    float scale=max(2,min(screen.x,screen.y)*eye.z);
    float2 p=(sv.xy-eye.xy*screen.xy)/scale;
    float lid=saturate(eye.w);
    if(abs(p.x)>.65 || abs(p.y)>.435 || lid<.006 || clock.z>=.995) return float4(0,0,0,1);
    float px=1/scale;
    float stress=saturate(shape.w);
    float lagAmt=shape.x>.0005?saturate(shape.x):stress;
    // Staged smooth ink-seal envelopes: sealRise (attack), sealBody (hold & gentle fade)
    float sealRise=smoothstep(.04,.82,stress);
    float sealBody=smoothstep(.04,.86,lagAmt);
    float sealAmt=max(sealRise,sealBody);
    // Continuous integrated event phase from animation.rs — ZERO uptime multiplication!
    float pPhase=material3.w;
    float2 gaze=clamp(motion.xy,-1,1);
    float strain=saturate(shape.y);
    float life=idleLife();
    float mg=saturate(strain+life+sealAmt);
    float t=clock.x*step(.0001,mg);
    float pulse=strain*(.25+.75*life)*sin(t*1.6)+.28*pulseLife(.4);
    float2 flow=strain*(.22+.78*life)*float2(sin(t*.69),cos(t*.88));
    float3 tint=saturate(color.rgb);
    float pitch=max(.0034,.0052-.0026*effects.y);
    float2 grid=p/float2(pitch,pitch*1.45);
    float2 block=floor(grid);
    float key=hash(block+6);
    float resolved=smoothstep(1.6,4.0,pitch/px);
    float2 xy=lerp(p,(block+.5)*float2(pitch,pitch*1.45),.62*resolved);
    float x=xy.x, y=xy.y-.224*x;
    float arch=pow(saturate(1-x*x*3.93),.64);
    float normalTop=-.214*arch*(1-.35*x)+.009*pulse;
    float top=lerp(.081,normalTop,pow(lid,1.06));
    float low=lerp(.081,.210*arch*(1+.22*x),smoothstep(.0,.86,lid));
    float gap=max(max(top-y,y-low),abs(x)-.505);
    float a=px*1.25;
    float3 chalk=float3(.94,.965,.995);
    float3 rose=lerp(tint,tint*float3(1.26,.20,.26)+float3(.08,0,.03),saturate((tint.r-tint.b)*1.7));
    float3 light=0;
    float4 regions=0;
    float glintRegion=0;
    float2 surface=p;
    float scleraMask=0;
    float2 scleraGrid=grid;
    float scleraRes=resolved;
    float scleraLum=1;
    float openMask=ink(gap,a);
    if(gap>.008) {
        float shutter=ink(max(normalTop-y,y-top),a)*ink(abs(x)-.505,a);
        shutter*=smoothstep(.0,.08,lid)*(1-smoothstep(.76,1,lid));
        if(shutter>.001) {
            float creases=wash(xy*float2(24,78)+flow*.15);
            float rimLip=exp2(-62*abs(top-y));
            light=lerp(chalk*.72,rose*.75,saturate(.22+.36*creases))*shutter*(.16+.40*smoothstep(.08,.88,lid))*(.40+.60*smoothstep(.0,.06,top-y))+chalk*.16*rimLip*shutter;
            regions.z=shutter;
        } else {
            // Torn broadside scraps pulse gently outward during Vermilion Seal!
            float2 ps=p*(1-.07*sealAmt);
            float2 k=ps*sign(y);
            if(y<0) k+=float2(.061,-.026);
            float torn=length((k-float2(-.293,.251))/float2(.33,.117));
            torn=min(torn,length((k-float2(-.478,.182))/float2(.114,.113)));
            if(torn>1.41 || gap<.044) {
                return float4(0,0,0,1);
            } else {
                float blot=wash(xy*float2(18,26)+flow*.18+8);
                float bite=wash(xy*float2(38,72)+21);
                float mask=ink(torn-.77+.79*(blot-.52)+.51*(bite-.45)+.29*(key-.5),.045);
                mask*=smoothstep(.049,.09,gap)*ink(abs(p.y)-.368,.036);
                light=lerp(chalk,rose,sealAmt*.35*step(.78,key))*mask*(.42+.50*bite)*smoothstep(.28,.55,blot+.29*key);
                regions.z=mask;
            }
        }
    } else {
        float2 irisTravel=float2(.305,.164);
        float border=.310+.006*pulse;
        float2 iris=globeUV(xy-float2(.014,0),irisTravel,.31)*.31;
        float r=length(iris), angle=atan2(iris.y,iris.x+1e-7);
        float3 sNorm=float3(0,0,1);
        float2 scleraUV=scleraSphere(float2(p.x-.014,p.y-.224*p.x),.57,sNorm);
        // Globe-anchored heterogeneous sumi-e / washi relief (crisp white broadside, no blotchy camo)
        float macroWash=wash(scleraUV*float2(4.2,5.6)+float2(2.3,1.1)+flow*.08);
        float woodGrain=wash(float2(scleraUV.x*14.+1.4*macroWash,scleraUV.y*28.+.45*sin(scleraUV.x*7.5))+flow*.12);
        float finePaper=wash(scleraUV*float2(44.,54.)+flow*.14);
        // Swept horizontal woodblock ink clouds & sculpted shaded pockets (not polka-dot blobs)
        float inkCloud=smoothstep(.36,.84,macroWash*.58+woodGrain*.42);
        float cornerOnly=smoothstep(.32,.62,abs(scleraUV.x)+(macroWash-.5)*.14);
        float flankBleed=cornerOnly*smoothstep(.38,.86,woodGrain*.65+macroWash*.35);
        float sumiBand=ink(abs(frac(scleraUV.y*6.2+.65*macroWash+.18*sin(scleraUV.x*7.))-.5)-.10,.16)*smoothstep(.38,.88,macroWash);
        // 3D normal lighting + lid shadows + tight subtle limbus contact crease
        float3 nPert=normalize(sNorm+float3((woodGrain-.5)*.18,(macroWash-.5)*.16,0));
        float3 lightDir=normalize(float3(-.34,-.40,.85));
        float diff=saturate(dot(nPert,lightDir));
        float rimLift=pow(saturate(1-sNorm.z),2.0)*smoothstep(-.1,.8,sNorm.x)*.12;
        float upperAO=smoothstep(.004,.175,y-top);
        float lowerAO=smoothstep(-.004,.095,low-y);
        float limbAO=exp2(-42*max(0,r-border));
        float wrap=.58+.42*pow(saturate(sNorm.z),.68);
        float scleraTone=saturate((.56+.50*diff+rimLift)*lerp(.40,1.,upperAO)*lerp(.60,1.,lowerAO)*(1-.06*limbAO)*wrap*lerp(.88,1.04,1-.25*inkCloud));
        scleraTone*=.94+.09*finePaper-.08*sumiBand;
        float irisMask=ink(r-border,a*1.6);
        regions.y=openMask*(1-irisMask);
        surface=lerp(scleraUV,iris,irisMask);
        // Curved, co-rotating typography coordinates for the open sclera
        scleraMask=regions.y;
        scleraGrid=scleraUV/float2(pitch,pitch*1.45);
        scleraRes=smoothstep(1.6,4.0,(pitch/px)*max(.32,sNorm.z));
        scleraLum=scleraTone;
        // Smooth envelope-driven ink wash wave expanding over sclera (NO discontinuous frac(t)!)
        float inkWaveR=.31+.28*sealBody;
        float inkWave=sealRise*(1.-.50*sealBody)*exp2(-26.*abs(r-inkWaveR))*(1.-smoothstep(.46,.64,r));
        float3 washGray=chalk*float3(.90,.91,.92);
        float3 sclera=lerp(chalk,washGray,saturate(inkCloud*.24+sumiBand*.16));
        sclera=lerp(sclera,rose*.86,flankBleed*.52);
        sclera*=scleraTone;
        sclera=lerp(sclera,rose*.85,inkWave*.48);
        light=sclera;
        float grain=wash(lerp(scleraUV,iris,.55)*float2(30,40)+flow*.14);
        if(r<border+.030) {
            // Graceful perspective-foreshortened SUMI-E INK APERTURE
            float pr=clamp(.074+.205*motion.z,.082,.232);
            float pScale=lerp(pr,pr*.76,sealBody);
            float span=saturate((r-pScale)/max(.04,border-pScale));
            // Expressive uneven vermilion dry-brush strokes — pure continuous integrated phase!
            const float RAY_N=15.0;
            float rayRot=pPhase*.42;
            float rayCoord=((angle-rayRot)/6.2831853+.5)*RAY_N+.07*pulse+.035*sin(3.*angle+6.*span+flow.x);
            float rayId=floor(rayCoord);
            float rayMod=rayId-RAY_N*floor(rayId/RAY_N);
            float raySeed=hash(float2(rayMod,4.));
            float raySeed2=hash(float2(rayMod+17.,9.));
            float local=abs(frac(rayCoord)-.5);
            float rayLen=.54+.42*raySeed;
            float reach=span/max(.2,rayLen);
            float taper=smoothstep(.12,1.0,reach);
            float bristle=.045*(wash(float2(cos(angle)*18.+span*6.,sin(angle)*18.))-.5);
            float width=(.16+.095*raySeed2)*(1.-.68*taper)+bristle;
            float wedge=ink(local-width,.055+px*9)*(1.-smoothstep(.86,1.06,reach));
            float subId=floor(rayCoord*2.+.5);
            float subMod=subId-(RAY_N*2.)*floor(subId/(RAY_N*2.));
            float sub=ink(abs(frac(rayCoord*2.+.5)-.5)-.08*(1.-smoothstep(.1,.65,span)),.06)*smoothstep(.02,.15,span)*(1.-smoothstep(.45,.72,span))*step(.35,hash(float2(subMod,12.)));
            float stamp=max(wedge*1.05,sub*.68);
            // ROTATING DOUBLE-RING VERMILION MAGIC SEAL — fast inertial spin, zero jump or backward unwind!
            float sRot1=angle+pPhase*1.15;
            float sRot2=angle-pPhase*1.65;
            float petalN=9.;
            // Smooth phased bloom: core -> inner ring -> glyphs -> outer ring, dissolves gracefully on grain
            float coreRev=smoothstep(.02,.48,max(sealRise,sealBody*.85));
            float ring2Rev=smoothstep(.12,.62,max(sealRise*.92,sealBody));
            float glyphRev=smoothstep(.20,.74,sealBody);
            float ring1Rev=smoothstep(.26,.82,sealBody);
            float fading=smoothstep(.02,.25,sealBody-sealRise);
            float dissolve=lerp(1.,smoothstep(.08,.72,sealBody+.35*(grain-.35)),fading);
            float sealRing1=ink(abs(r-.222)-.011,a*1.5)*smoothstep(.18,.78,abs(frac(sRot1*petalN/6.2831853)-.5)*2.0)*ring1Rev;
            float sealRing2=ink(abs(r-.148)-.009,a*1.4)*ring2Rev;
            float sealGlyph=ink(abs(frac(sRot2*(petalN*2.)/6.2831853)-.5)-.14,.05)*smoothstep(.162,.170,r)*(1.-smoothstep(.202,.210,r))*glyphRev;
            float sealCore=ink(abs(r-pScale-.015)-.008,a*1.5)*(1.-smoothstep(.2,.8,abs(frac(sRot2*3./6.2831853)-.5)))*coreRev;
            float sealLayer=saturate(sealRing1+sealRing2*.85+sealGlyph+sealCore)*dissolve;
            [branch] if(clock.w>.64) {
                float inkSlit=ink(abs(frac(rayCoord*4+.22*grain)-.5)-.065,.075+px*14);
                stamp*=1-.28*inkSlit*smoothstep(.20,.90,span);
            }
            float sideLight=.82+.20*saturate(.54-.68*iris.x/border-.48*iris.y/border);
            float3 irisCol=lerp(chalk*float3(.95,.96,.98),rose,saturate(stamp+sealLayer))*sideLight;
            // Bold hand-drawn black curved sumi-e limbal arc
            float limbal=ink(abs(r-border+.006*(grain-.5))-.019,a*2.0);
            irisCol=lerp(irisCol,float3(.03,.03,.035),limbal*.95);
            // Deep velvety black ink aperture (soft subtle lotus petal modulation using continuous phase!)
            float pWave=.007*sealBody*cos(angle*petalN-pPhase*1.85);
            float pd=r-pScale-pWave;
            float hole=ink(pd,a*1.5);
            irisCol*=1-.995*hole;
            // Graceful curved calligraphic lacquer specular crescent (NOT stamped white circle!)
            float2 gUV=glassUV(xy-float2(.014,0),irisTravel,.31);
            float2 q=iris/max(pScale,.001);
            float2 lag=gaze*float2(.20,.30)+.024*float2(pulseLife(.7),pulseLife(2.2));
            float cR=length((q+lag*.8)*float2(1.0,1.06));
            float crescent=exp2(-38*abs(cR-.58))*smoothstep(.15,.72,-q.y-.1)*smoothstep(.15,.72,-q.x-.05);
            float pinpoint=exp2(-120*dot(q-float2(.26,.34)+lag*.55,q-float2(.26,.34)+lag*.55))*.58;
            float glassArc=exp2(-62*abs(length(gUV*float2(1.04,1))-.82))*smoothstep(.25,.70,-gUV.y)*smoothstep(-.35,.2,-gUV.x);
            float gleam=(1.05*crescent+pinpoint)*irisMask*hole;
            irisCol+=chalk*(gleam+.22*glassArc*irisMask*(1-hole));
            light=lerp(sclera,irisCol,ink(r-border-.019,a*2.2));
            regions.x=openMask*irisMask*(1-hole);
            regions.w=openMask*irisMask*ink(abs(pd)-.018,a*2.5)*(1-hole);
            glintRegion=openMask*saturate(gleam+.22*glassArc);
        }
        light*=openMask*(.84+.18*grain);
    }
    float press=1;
    float2 pGrid=lerp(grid,scleraGrid,scleraMask);
    float pKey=lerp(key,hash(floor(scleraGrid)+6),scleraMask);
    float pRes=lerp(resolved,scleraRes,scleraMask);
    [branch] if(clock.w>.62) {
        float detailPx=lerp(pitch/px,(pitch/px)*saturate(scleraRes+.35),scleraMask);
        float mark=type(frac(pGrid),pKey,smoothstep(2.6,5.5,detailPx));
        // Tone-modulated glyph density on the curved sclera: crisp white crown, textured flanks
        float shadeWeight=lerp(1.0,lerp(1.38,.62,scleraLum),scleraMask);
        press=lerp(.46+1.02*mark,lerp(.44+1.02*mark,.54+.90*mark,scleraLum),scleraMask*0.65);
        press=lerp(1.,press,lerp(1.,saturate(shadeWeight),scleraMask*0.45));
    }
    float2 edge=abs(frac(pGrid)-.5);
    press*=1-pRes*.54*smoothstep(.34,.54,max(edge.x,edge.y));
    press*=1-effects.x*(1-pKey)*.46*pRes;
    light*=lerp(1,press,authoredPatternWeight(regions,glintRegion))+.16*color.w;
    light=finishMaterial(light,p,surface,px,regions,glintRegion);
    return float4(saturate(light*smoothstep(.006,.20,lid)*(1-smoothstep(.76,.995,clock.z))),1);
}
