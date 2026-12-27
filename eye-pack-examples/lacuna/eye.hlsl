// LACUNA | a graphite wheel and a contracting scarlet corona under heavy ink.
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
    return lerp(.40,mark*ink(max(f.x,f.y)-.45,.13),detail);
}
float4 PSMain(float4 sv:SV_Position):SV_Target {
    float scale=max(2,min(screen.x,screen.y)*eye.z);
    float2 p=(sv.xy-eye.xy*screen.xy)/scale;
    float lid=saturate(eye.w);
    if(abs(p.x)>.65 || abs(p.y)>.435 || lid<.006 || clock.z>=.995) return float4(0,0,0,1);
    float px=1/scale, aa=max(px,.0008);
    float stress=saturate(shape.w);
    float2 gaze=clamp(motion.xy,-1,1);
    float strain=saturate(shape.y);
    float life=idleLife();
    float mg=saturate(strain+life+stress);
    float t=clock.x*step(.0001,mg);
    float pulse=strain*(.25+.75*life)*sin(t*1.55)+.30*pulseLife(2.1);
    float2 flow=strain*(.24+.76*life)*float2(sin(t*.69),cos(t*.88));
    float3 tint=saturate(color.rgb);
    float x=p.x, y=p.y-.268*x+.016;
    float arch=saturate(1-x*x*3.62);
    float fullBrow=-.192*pow(arch,.70)+.036*x+.008*pulse;
    float fullBase=.216*pow(arch,.84)-.056*x;
    float brow=lerp(.058,fullBrow,pow(lid,1.08));
    float base=lerp(.058,fullBase,smoothstep(.0,.86,lid));
    float gap=max(max(brow-y,y-base),abs(x)-.530);
    float fullGap=max(max(fullBrow-y,y-fullBase),abs(x)-.530);
    float pitch=max(.0036,.0049-.0022*effects.y);
    float2 grid=p/float2(pitch,pitch*1.45);
    float2 block=floor(grid);
    float fleck=hash(block+1);
    float resolved=smoothstep(1.3,3.6,pitch/px);
    float3 ash=float3(.89,.875,.85);
    float3 coal=tint*float3(1.15,.22,.20);
    float3 darkCoal=tint*float3(.46,.11,.10);
    float3 light=0;
    float print=1;
    float4 regions=0;
    float glintRegion=0;
    float2 surface=p;
    float scleraMask=0;
    float2 sGrid1=grid;
    float2 sGrid2=grid*.42;
    float sRes=resolved;
    float sPocket=0;
    float sDiff=1;
    float aperture=ink(gap,aa*1.2);
    if(gap>.006) {
        float shutter=ink(fullGap,aa*1.2)*smoothstep(.0,.07,lid)*(1-smoothstep(.88,1,lid));
        if(shutter>.001 && y<brow+.012) {
            float fold=wash(p*float2(14,48)+flow*.14);
            float grain=wash(p*float2(32,120)+3);
            float rimLip=exp2(-62*abs(brow-y));
            float crease=exp2(-48*abs(brow-y-.045*arch));
            light=lerp(darkCoal*.36,coal*.30,fold*.6+grain*.4)*(1-.44*crease)+ash*.048*rimLip*arch;
            light*=shutter;
            regions.z=shutter;
        } else {
            float2 k=(block+.5)*float2(pitch,pitch*1.45)*sign(y);
            if(y<0) k+=float2(-.072,-.024);
            float daub=length((k-float2(-.262,.248))/float2(.205,.074));
            daub=min(daub,length((k-float2(.392,.168))/float2(.148,.042)));
            float haze=wash(p*float2(6.5,38)+flow*.22+7);
            float scrape=wash(p*float2(19,132)+haze);
            float ridge=ink(abs(fullGap-.046-.011*haze)-.004,.010);
            float hoodBand=smoothstep(.015,.16,fullGap)*ink(fullGap-.185,.13);
            light=lerp(darkCoal,coal,.52)*(.22*hoodBand*haze*scrape+.27*ridge*(.55+.45*scrape));
            float outerWash=smoothstep(.16,.50,abs(x))*exp2(-11*max(0,fullGap));
            light+=darkCoal*.42*outerWash*haze;
            if(daub<1.65 && fullGap>.052) {
                float plate=wash(k*float2(26,58));
                float chip=ink(daub-.74+.92*(plate-.48)+.39*(fleck-.5),.075);
                light+=ash*chip*(.45+.44*fleck);
            }
            light*=ink(abs(x)-.555,.048)*ink(abs(p.y)-.360,.050);
            regions.z=ink(fullGap-.17,.13)*ink(abs(x)-.555,.048);
        }
    } else {
        float2 irisTravel=float2(.292,.146);
        float irisR=.304;
        float2 d=globeUV(p+float2(.020,0),irisTravel,irisR)*irisR;
        float envFract=smoothstep(.02,.92,stress);
        float lagVal=shape.x>.0005?saturate(shape.x):envFract;
        float plateOpen=smoothstep(.04,.74,max(envFract,lagVal*.88));
        float eclipseAmt=smoothstep(.16,.88,lagVal);
        float r0=length(d), theta0=atan2(d.y,d.x+1e-7);
        // CARBON SHELL FRACTURE: 6 irregular beveled armor plates part smoothly FIRST,
        // revealing the glowing 3D charcoal lunar eclipse inside!
        float plateN=6.;
        float angW=(theta0/6.2831853+.5)*plateN+.16*sin(r0*18.+.9*theta0);
        float plateId=floor(angW);
        float plateMod=plateId-plateN*floor(plateId/plateN);
        float pSeed=hash(float2(plateMod,4.7));
        float pSeed2=hash(float2(plateMod+11.3,2.9));
        float seamF=abs(frac(angW)-.5);
        // Hairline fissure widens smoothly with depth shadow on adjacent face
        float seamGap=(.0025+.052*plateOpen*(.55+.65*pSeed));
        float inSeam=ink(seamF-seamGap,.018+px*6)*smoothstep(.03,.12,r0)*(1-smoothstep(.29,.31,r0));
        float seamBevelL=exp2(-28.*abs(frac(angW)-(.5-seamGap)))*step(.05,plateOpen);
        float seamBevelR=exp2(-28.*abs(frac(angW)-(.5+seamGap)))*step(.05,plateOpen);
        float pAng=(plateMod+.5)/plateN*6.2831853-3.14159265;
        float2 plateDir=float2(cos(pAng),sin(pAng));
        float2 plateTan=float2(-plateDir.y,plateDir.x);
        float2 dPlate=d-(plateDir*(.125*plateOpen*(.55+.45*pSeed))+plateTan*(.024*plateOpen*(pSeed2-.5)))*irisR;
        // Volumetric spherically rotating crimson-charcoal sclera behind stationary dark hood
        float3 sNorm=float3(0,0,1);
        float2 scleraUV=scleraSphere(float2(p.x+.020,p.y-.268*p.x+.016),.57,sNorm);
        // Uneven darkened charcoal pockets & crimson-ash fibrous relief (globe-anchored)
        float pMacro=wash(scleraUV*float2(4.8,6.4)+float2(1.7,4.1)+flow*.10);
        float pSub=wash(scleraUV*float2(11.5,14.5)+pMacro*2.2+flow*.16);
        float pFine=wash(scleraUV*float2(34.,26.)+flow*.12);
        float darkPocket=smoothstep(.34,.78,pMacro*.60+pSub*.40);
        float sfSide=sign(scleraUV.x);
        float2 sf=float2(abs(scleraUV.x),scleraUV.y+.06*sfSide);
        float sWave=sf.y*12.5+1.05*sin(sf.x*15.+4.2*pMacro+flow.x*.25)+1.85*pSub;
        float v1=ink(abs(frac(sWave)-.5)-.055,.075+px*8);
        float v2=ink(abs(frac(sWave*2.15+.65*pSub)-.5)-.036,.065+px*14)*smoothstep(.30,.78,pMacro);
        float cornerStain=smoothstep(.10,.42,abs(scleraUV.x)+(pMacro-.5)*.16);
        float veinCover=saturate(v1*.86+v2*.54)*(.35+.65*cornerStain);
        // Sculpted 3D normal-based lighting with subtle graphite grazing sheen
        float3 nPert=normalize(sNorm+float3((pSub-.5)*.26,(pMacro-.5)*.24,0));
        float3 lightDir=normalize(float3(-.34,-.38,.86));
        float diffuse=pow(saturate(dot(nPert,lightDir)),1.25);
        float specRoll=pow(saturate(dot(nPert,normalize(float3(-.20,-.28,.94)))),6.0)*.28;
        float lidOpen=smoothstep(.008,.12,-gap);
        float limbAO=exp2(-13*max(0,r0-irisR));
        float wrap=pow(saturate(sNorm.z),.88);
        float3 charcoal=darkCoal*float3(.22,.18,.18);
        float3 ridgeTone=lerp(darkCoal,ash*.64,.22+.64*diffuse);
        float3 scleraTone=lerp(ridgeTone,charcoal,darkPocket*.74);
        scleraTone=lerp(scleraTone,lerp(darkCoal,coal,.78)*(.62+.52*pSub),saturate(veinCover*.76+cornerStain*.40*(.45+.55*pMacro)));
        scleraTone=(scleraTone+ash*specRoll*.46)*lidOpen*(1-.34*limbAO)*wrap*(.82+.28*pFine);
        float rim=irisR+.005*pulse+.010*plateOpen;
        float r=length(dPlate), theta=atan2(dPlate.y,dPlate.x+1e-7);
        float irisMask=ink(r-rim,aa*1.6);
        regions.y=aperture*(1-irisMask);
        surface=lerp(scleraUV,dPlate,irisMask);
        scleraMask=regions.y;
        sGrid1=scleraUV/float2(pitch,pitch*1.45);
        sGrid2=scleraUV/float2(pitch*2.35,pitch*3.35);
        sRes=smoothstep(1.3,3.6,(pitch/px)*max(.30,sNorm.z));
        sPocket=darkPocket;
        sDiff=diffuse;
        light=scleraTone;
        if(r0<rim+.048) {
            // Rebuilt DEEP ASYMMETRIC APERTURE (no regular red gear teeth; notches scale with pr!)
            float pr=clamp(.068+.185*motion.z,.082,.215);
            float notchScale=clamp(pr/.14,.55,1.25);
            // Only 2–3 subtle irregular carved breaks rather than a periodic cogwheel
            float n1=exp2(-18.*pow(sin((theta0-1.15)*.5),2.))*.011;
            float n2=exp2(-26.*pow(sin((theta0+2.05)*.5),2.))*.008;
            float microJag=.0035*(wash(float2(cos(theta0)*3.5+1.2,sin(theta0)*3.5+2.1))-.5);
            float jag=(n1+n2+microJag)*notchScale;
            // Click parts the carbon shell open wider around the emerging lunar eclipse!
            float cavityR=pr*(1+.54*plateOpen)+jag;
            float holeDist=r0-cavityR;
            float hole=ink(holeDist,aa*2.0);
            float pRimStep=ink(abs(holeDist-.010)-.005,aa*1.8);
            float pBevel=exp2(-40*abs(holeDist-.020))*smoothstep(.1,.8,n1+n2+.25);
            float span=saturate((r-pr)/max(.035,rim-pr));
            float grain=wash(dPlate*48+flow*.20);
            float macro=wash(float2(theta*2.8,r*11)+flow*.22);
            float c1=theta*14.324+.32*sin(theta*5+14*span)+.05*flow.x;
            float c2=theta*36.28+.24*sin(theta*11+28*span)+.4*macro;
            float cables=ink(abs(frac(c1)-.5)-.22,.10+px*22);
            float fibres=ink(abs(frac(c2)-.5)-.13,.08+px*34);
            float valley=wash(float2(4.2*sin(theta),span*8.5)+flow*.2);
            float rings=ink(abs(frac(span*10+1.2*valley)-.5)-.08,.12+px*18);
            float value=(.65+.22*grain+.18*macro-.20*cables-.16*fibres+.12*rings)*(.78+.28*saturate(.52-dPlate.x*2.4-dPlate.y*1.9));
            [branch] if(clock.w>.62) {
                float fil=wash(float2(48*sin(theta),span*18)+2.4*grain);
                float crypt=ink(abs(frac(theta*7.0+.28*fil)-.5)-.085,.08+px*14)*smoothstep(.12,.45,span)*(1-smoothstep(.76,.98,span));
                value+=.22*(fil-.5)-.24*crypt;
            }
            // Uneven asymmetric crimson ink stains & branches (longest branch downward-left; rich graphite stays exposed!)
            float brDown=exp2(-5.5*pow(sin((theta-1.85)*.5),2.))*.58;
            float brRight=exp2(-10.*pow(sin((theta+.18)*.5),2.))*.34;
            float brTop=exp2(-14.*pow(sin((theta+1.95)*.5),2.))*.24;
            float jitter=wash(float2(cos(theta)*4.2+1.7,sin(theta)*4.2+2.3)+flow*.14)+.30*grain;
            float coronaLen=(.05+brDown+brRight+brTop+.10*plateOpen+.05*life)*(.58+.78*jitter);
            float coronaMask=ink(span-coronaLen,.10+.04*fibres)*smoothstep(.0,.03,span);
            float coronaTex=.64+.48*grain-.28*fibres;
            float bleed=ink(span-coronaLen*1.28,.16)*ink(abs(frac(c2*.5)-.5)-.14,.09)*smoothstep(.14,.5,brDown+brRight*.6);
            float3 irisCol=ash*saturate(value);
            float3 scarlet=tint*float3(1.22,.16,.14);
            irisCol=lerp(irisCol,scarlet*coronaTex,saturate(coronaMask*.92+bleed*.52));
            // Subtle dark beveled lip hugging the carved aperture (NO red gear halo!)
            irisCol=lerp(irisCol,float3(.06,.05,.055),pRimStep*.82);
            irisCol+=scarlet*.22*pBevel;
            // Sculpted fissure seams between parted carbon armor plates + cold rim highlight, shadow & rare sparks
            float seamSpark=step(.90,hash(floor(d*98)+floor(t*10.)))*inSeam*plateOpen;
            float3 seamCol=scarlet*.68*plateOpen+ash*.90*seamSpark;
            irisCol=lerp(irisCol,float3(.008,.006,.008),inSeam*plateOpen*.97);
            irisCol+=seamCol*inSeam*plateOpen;
            irisCol+=ash*.24*seamBevelL*irisMask*(1.-hole);
            irisCol*=1.-.38*seamBevelR*irisMask*(1.-hole);
            // Bold dark charcoal outer limbal bevel
            float limbalTrench=smoothstep(.82,.965,span)*(1-smoothstep(.97,1.03,r/rim));
            float outerRing=ink(abs(r-rim)-.017,aa*2.2);
            irisCol*=1-.78*limbalTrench;
            // Deep void cavity + VOLUMETRIC 3D CARBON LUNAR ECLIPSE on click!
            float3 cavityCol=float3(0.,0.,0.);
            if(eclipseAmt>.01 && hole>.005) {
                float moonR=max(cavityR*.86,.04);
                float2 mUV=d/moonR;
                float mr2=dot(mUV,mUV);
                if(mr2<1.18) {
                    float mz=sqrt(saturate(1.-min(mr2,1.)));
                    float3 mBaseN=normalize(float3(mUV.x,mUV.y,mz));
                    // Procedural multi-scale rocky cratered basalt relief perturbing the sphere normal
                    float cr1=wash(mUV*5.8+float2(2.3,1.1));
                    float2 crUV=mUV*13.5+cr1*1.8+float2(-3.1,4.7);
                    float cr2=wash(crUV);
                    float cr3=wash(mUV*28.0-cr2*1.4);
                    // Discrete sunken craters
                    float2 cc=floor(mUV*4.8);
                    float ch=hash(cc+5.3);
                    float cd=length(frac(mUV*4.8)-.5);
                    float crater=step(.58,ch)*(smoothstep(.16,.30,cd)*(1.-smoothstep(.30,.42,cd))*0.55 - smoothstep(.32,.05,cd)*0.85);
                    float relief=(cr1*.50+cr2*.32+cr3*.18+crater*.35)-.5;
                    float3 mGrad=float3(wash(crUV+float2(.08,0))-cr2, wash(crUV+float2(0,.08))-cr2, 0.)*2.8;
                    float3 mN=normalize(mBaseN+mGrad+float3(mUV*.14*crater,0.));
                    // Grazing eclipse light sweeps smoothly around the moon's convex limb using continuous phase!
                    float lAng=-1.15+material3.w*.55+.35*eclipseAmt;
                    float3 lDir=normalize(float3(cos(lAng),sin(lAng),-.26));
                    float ndl=dot(mN,lDir);
                    // Deep charcoal-black moon sphere with crisp glowing crimson-to-silver eclipse crescent!
                    float limb=pow(saturate(1.-mz),2.25);
                    float litHem=smoothstep(.08,.62,ndl);
                    float crescent=litHem*(.22+.78*limb);
                    float hotRim=pow(saturate(smoothstep(.24,.88,ndl)*limb),1.25);
                    float coronaRim=exp2(-34.*abs(sqrt(mr2)-1.01))*smoothstep(.15,.80,dot(normalize(float3(mUV,0.01)),float3(cos(lAng),sin(lAng),0.)));
                    // Basalt craters stay subtle & dark, revealed strictly along the glowing terminator!
                    float basalt=smoothstep(.20,.86,.35+.95*relief)*.16*smoothstep(-.08,.55,ndl)*eclipseAmt;
                    float3 eclTint=lerp(scarlet*1.05,ash*1.16,saturate(hotRim*1.35-.10));
                    float3 moonLight=float3(.008,.006,.008)*eclipseAmt+lerp(scarlet*.45,ash,hotRim)*basalt;
                    moonLight+=eclTint*(crescent*.68+hotRim*1.22+coronaRim*1.35)*eclipseAmt;
                    // Subtle faint ember dust near illuminated eclipse limb only
                    float dusk=exp2(-14.*max(0.,sqrt(mr2)-.98))*eclipseAmt*.24*smoothstep(.0,.75,dot(normalize(float3(mUV,0.01)),float3(cos(lAng),sin(lAng),0.)));
                    moonLight+=scarlet*dusk*saturate(1.-smoothstep(.96,1.18,sqrt(mr2)));
                    cavityCol=moonLight*ink(sqrt(mr2)-1.16,.04);
                }
            }
            irisCol=lerp(irisCol,cavityCol,hole);
            // Two refined curved convex corneal catchlights (glassUV) — stay visible at small pupil sizes!
            float2 gUV=glassUV(p+float2(.020,0),irisTravel,irisR);
            float2 gl1=gUV*float2(.95,1.08)+float2(.28,.30);
            float2 gl2=gUV-float2(.24,.28);
            float primarySpec=ink(length(gl1*float2(1.0,1.35))-.105,.028)*smoothstep(.01,.05,abs(gl1.x+.02));
            float crispDrop=ink(length((gUV+float2(.25,.29))*float2(1.0,1.22))-.058,.026);
            float secondary=exp2(-260*dot(gl2,gl2))*.68;
            float glassArc=exp2(-60*abs(length(gUV*float2(1.05,1))-.80))*smoothstep(.2,.68,-gUV.y)*smoothstep(-.3,.25,-gUV.x);
            float gloss=(.96*crispDrop+.44*primarySpec+secondary+.26*glassArc)*(.94+.06*pulseLife(2.3));
            // Keep key highlight crisp over both dark cavity and small-pupil iris (never over eyelid!)
            irisCol+=ash*(gloss*hole*(1.-.45*eclipseAmt)+(.68*crispDrop+.28*glassArc+.26*secondary)*(1.-hole)*irisMask);
            irisCol=lerp(irisCol,float3(.015,.012,.012),outerRing*.88);
            light=lerp(scleraTone,irisCol,ink(r-rim-.013,aa*2.5));
            regions.x=aperture*irisMask*(1-hole);
            regions.w=aperture*irisMask*ink(abs(holeDist)-.025,aa*3)*(1-hole);
            glintRegion=aperture*saturate(gloss);
        }
        float hood=smoothstep(.010,.165,y-brow);
        float lowerShade=smoothstep(-.002,.075,base-y);
        float shadow=lerp(.045,1,hood)*lerp(.25,1,lowerShade)*(1-.24*(1-irisMask)*smoothstep(.16,.51,abs(x)));
        light*=shadow*(.86+.14*wash(p*float2(11,19)+flow*.35));
    }
    float2 pGrid=lerp(grid,sGrid1,scleraMask);
    float pFleck=lerp(fleck,hash(floor(sGrid1)+1),scleraMask);
    float pRes=lerp(resolved,sRes,scleraMask);
    [branch] if(clock.w>.72) {
        float finePx=lerp(pitch/px,(pitch/px)*saturate(sRes+.35),scleraMask);
        float mark=type(frac(pGrid),pFleck,smoothstep(2.4,5.4,finePx));
        float optFade=lerp(1,.62,saturate(regions.x+glintRegion));
        float finePrint=lerp(1,.44+1.06*mark,optFade);
        // Multi-scale curved macro ASCII shadow glyphs in recessed carbon pockets
        float macroKey=hash(floor(sGrid2)+19.3);
        float macroMark=type(frac(sGrid2),macroKey,smoothstep(2.0,4.8,finePx*2.2));
        float pocketMask=scleraMask*saturate(.30+.75*sPocket+.42*(1-sDiff));
        float macroPrint=lerp(1.,.20+1.18*macroMark,pocketMask*.82);
        print=finePrint*macroPrint;
    }
    print*=1-.52*pRes*smoothstep(.26,.52,abs(frac(pGrid.y)-.5));
    print*=1-.44*effects.x*(1-pFleck)*pRes;
    light*=lerp(1,print,authoredPatternWeight(regions,glintRegion))+.24*color.w;
    light=finishMaterial(light,p,surface,px,regions,glintRegion);
    return float4(saturate(light*smoothstep(.006,.22,lid)*(1-smoothstep(.76,.995,clock.z))),1);
}
