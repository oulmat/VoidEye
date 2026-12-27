// NOCTILUCA | woven sparks inside an empty socket, three hairline reflections.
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
float thread(float d,float extent,float px) {
    return ink(abs(d)-.00062,px*1.05)*saturate(.0022/px)*extent;
}
float4 PSMain(float4 sv:SV_Position):SV_Target {
    float scale=max(2,min(screen.x,screen.y)*eye.z);
    float2 p=(sv.xy-eye.xy*screen.xy)/scale;
    float lid=saturate(eye.w);
    float surroundFloor=material0.z>.001?.108:0;
    if(abs(p.x)>.65 || abs(p.y)>.435 || clock.z>=.995 || (lid<.006 && surroundFloor==0)) return float4(0,0,0,1);
    float opening=smoothstep(.006,.44,lid);
    float surround=lerp(surroundFloor,1,opening);
    float awake=1-smoothstep(.76,.995,clock.z);
    float px=1/scale;
    float stress=saturate(shape.w);
    float glitch=saturate(clock.y*effects.z);
    if(glitch>.001) {
        float tear=hash(float2(floor(p.y*63),floor(clock.x*16)));
        p.x+=glitch*(.024+.056*step(.82,tear))*(tear-.5)*saturate((.63-abs(p.x))*14);
    }
    float2 gaze=clamp(motion.xy,-1,1);
    float strain=saturate(shape.y);
    float life=idleLife();
    float mg=saturate(strain+life+stress);
    float t=clock.x*step(.0001,mg);
    float pulse=strain*(.22+.78*life)*sin(t*1.6)+.35*pulseLife(1.7);
    float2 flow=strain*(.22+.78*life)*float2(sin(t*.69),cos(t*.88));
    float3 tint=saturate(color.rgb);
    float palette=clamp(material3.w,0,2);
    float3 authored=palette<.5?float3(.34,.66,.68):
        (palette<1.5?float3(.88,.36,.20):
         float3(.67,.47,.93));
    float automatic=1-smoothstep(.0001,.001,length(tint-float3(.90,.12,.10)));
    tint=lerp(tint,authored,automatic);

    float x=p.x, y=p.y+.115*x;
    float arch=saturate(1-4*x*x);
    float top=lerp(.077,-.170*arch+.068*x,pow(lid,1.06));
    float low=lerp(.077,.164*arch+.055*x,smoothstep(.0,.86,lid));
    float cut=max(max(top-y,y-low),abs(x)-.510);
    float pitch=max(.0024,.0060-.0026*effects.y);
    float resolved=smoothstep(1.2,3.4,pitch/px);
    float2 g=p/pitch;
    g.x+=frac(floor(g.y)*.5)*.30;
    float2 tile=floor(g);
    float key=hash(tile+17);
    float2 sampleP=p-(frac(g)-.5)*pitch*.72*resolved;
    float3 pearl=lerp(tint,float3(.97,.94,.93),.78);
    float3 fire=lerp(tint,pearl,.26);
    float3 deep=tint*float3(.32,.28,.30);
    float3 light=0;
    float3 glint=0;
    float4 regions=0;
    float glintRegion=0;
    float2 surface=p;
    // BIOLUMINESCENT EXCITATION WAVE phase (gentle, NO strobe, NO cat-slit!)
    float waveAmt=smoothstep(.02,.90,stress);
    float wavePos=frac(t*(.62+.55*waveAmt))*1.35;
    float idlePulse=life*.22*pow(saturate(sin(t*.75)*0.5+0.5),3.0);
    if(lid>.006 && cut<.009) {
        float2 irisTravel=float2(.265,.110);
        float irisRef=.172;
        float2 ip=globeUV(sampleP+float2(.008,0),irisTravel,irisRef)*irisRef;
        float iradius=.182+.009*pulse+.008*waveAmt;
        float r=length(ip)/iradius;
        float aperture=ink(cut,px*1.9);
        float discMask=ink(r-.99,.042);
        regions.y=aperture*(1-discMask);
        float2 sUV=globeUV(p+float2(.008,0),irisTravel*.45,1.);
        float tearDrop=saturate(-cut*10)*ink(abs(sUV.x)-.48,.16);
        float sDust=wash(sUV*float2(24,18)+flow*.18);
        float sHalo=exp2(-6.5*max(0,r-.96));
        float bioHalo=exp2(-12*abs(r-.98-wavePos*.22))*waveAmt*.42;
        float3 sclera=lerp(deep*.85,tint*.62,sHalo*.58)*tearDrop*(.46+.54*smoothstep(.38,.90,key))*(.68+.32*sDust)+pearl*bioHalo*tearDrop;
        surface=lerp(sUV,ip,discMask);
        light=sclera;
        if(r<1.04) {
            float pr=clamp(.22+.52*motion.z,.24,.68);
            float theta=atan2(ip.y,ip.x+1e-7);
            float depth=r-pr;
            float holeMask=ink(depth,px*2.2/iradius);
            regions.x=aperture*discMask*(1-holeMask);
            regions.w=aperture*discMask*ink(abs(depth)-.065,px*2.2/iradius)*(1-holeMask);
            float span=saturate(depth/max(.08,1-pr));
            // Organic deep-sea filament sway with staggered layer phase (NO harsh slit!)
            float sway=waveAmt*.085*sin(span*5.0-t*4.2+theta*3.0)+.032*sin(11*span+3*theta+.58*flow.x)+.045*flow.y;
            float ray=(theta+sway)*12.7324;
            float secId=floor(frac(ray/64)*64);
            float sector=hash(float2(secId,21));
            float primarySpoke=ink(abs(frac(ray)-.5)-.165,.095);
            float twinSpoke=ink(abs(frac(ray*2+.5)-.5)-.08,.10)*(.35+.65*sector);
            float underWeave=ink(abs(frac(ray+.5)-.5)-.22,.14)*ink(abs(frac(span*7.5+.15*sin(theta*9))-.5)-.16,.12);
            float weft1=ink(abs(frac(span*8.0+.14*sin(theta*8+flow.x))-.5)-.10,.11);
            float weft2=ink(abs(frac(span*14.4-.15*cos(theta*6-flow.y))-.5)-.07,.10);
            float collar=ink(abs(span-.14-.04*sin(theta*10+pulse))-.035,.065);
            float outerRim=ink(abs(r-.945)-.024,.035)*(.45+.55*sector);
            float knot=weft1*primarySpoke;
            // Expanding radial (Cand A) or spiral (Cand B) bioluminescent wave!
            float waveArg=span+.22*theta/3.14159;
            float bioWave=(exp2(-18*abs(frac(waveArg-t*.68*step(.001,waveAmt+idlePulse))-.5))*1.38*waveAmt
                          +exp2(-26*abs(frac(waveArg-t*.32*step(.001,idlePulse))-.5))*idlePulse);
            float nodeLit=bioWave*(.45+1.65*knot+.95*weft2+.58*collar);
            float gleam=1.18*primarySpoke*(.48+.72*sector)+.52*twinSpoke+.68*weft1+.95*collar+.68*outerRim+.78*knot+nodeLit;
            gleam=max(gleam,.24*underWeave);
            [branch] if(clock.w>.62) {
                float microWeft=ink(abs(frac(span*19+.22*sin(theta*16+flow.x))-.5)-.075,.11);
                float beads=ink(abs(frac(ray*3+.18*flow.y)-.5)-.12,.11)*weft2;
                gleam+=.38*microWeft*primarySpoke+.52*beads*(1.+bioWave*.85);
            }
            float dome=.76+.28*saturate(.58-ip.x*2.8-ip.y*2.5);
            float lidShade=smoothstep(-.008,.075,-cut);
            float limbalDark=1-.45*smoothstep(.92,1.01,r);
            float3 yarn=lerp(fire,pearl,saturate(.65*collar+.55*knot+.28*outerRim+.55*bioWave+.10*pulse));
            float3 woven=lerp(deep*.36,yarn*gleam*1.24,saturate(.22+.78*gleam))*dome*lidShade*limbalDark;
            woven*=(.66+.58*key)*smoothstep(-.014,.045,depth)*discMask;
            // Independent crisp stippled oval corneal catchlight + companion speck
            float2 pupilUnit=ip/max(iradius*pr,.001);
            float2 lag=gaze*float2(.24,.28)+.028*float2(pulseLife(1.9),pulseLife(.4));
            float2 spec=pupilUnit+float2(.18,.40)+lag;
            float sheen=ink(length(spec*float2(1.08,.92))-.20,.060)*(.58+.62*smoothstep(.25,.75,key));
            float companion=.62*ink(length(pupilUnit-float2(.24,.36)+lag*.55)-.09,.042);
            glint=pearl*(1.62*sheen+.95*companion)*discMask*holeMask*(.94+.06*pulseLife(1.6));
            glintRegion=aperture*saturate(sheen+companion)*discMask*holeMask;
            light=lerp(sclera,woven+glint,discMask);
        }
        light*=aperture*opening;
    } else if(y<-.118 && y>-.382) {
        float z=x*5.26+.32;
        float id=floor(z);
        float seed=hash(float2(id,3));
        float taper=saturate((-y-.130-.052*seed+.015*flow.x)/.175);
        float tooth=abs(frac(z)-.44+.34*taper+.08*flow.y);
        float band=ink(tooth-(.10+.17*seed)*taper,.038);
        float fade=taper*ink(-y-.312,.066)*ink(abs(x)-.462,.088);
        light=tint*band*fade*(.30+.88*key)*(.78+.18*sin(id+flow.x))*surround;
        regions.z=band*fade;
    }
    float d=length(frac(g)-.5);
    float dots=ink(d-.398-.060*(key-.5),.052+.42*px/pitch);
    light*=lerp(.80,lerp(.58,dots,resolved),authoredPatternWeight(regions,glintRegion))*(1-effects.x*.56*(1-key));
    // Three deep-sea silk filaments arch/sway with staggered phase lag on click!
    if(y>.044) {
        float wave=(.004+.024*waveAmt+.011*life)*(strain+.5*waveAmt)*sin(10*x+t*(.73+1.9*waveAmt));
        float arc=.234-.48*x*x+.014*x+wave;
        float main=thread(y-arc,smoothstep(-.52,-.28,x)*ink(x-.438,.062),px);
        float curlWave=(.013*life+.022*waveAmt)*sin(x*8-t*(.49+1.6*waveAmt)+1.5);
        float tailWave=(.015*life+.026*waveAmt)*sin(x*5+t*(.91+1.8*waveAmt)-.8);
        float curl=thread(y-arc-.024+.73*(x+.094)*(x+.094)+curlWave,ink(abs(x+.205)-.156,.086),px);
        float tail=thread(y-arc-.114+.16*(x-.34)+tailWave,smoothstep(.042,.26,x)*ink(x-.58,.026),px);
        float filament=(main+.78*curl+.66*tail)*smoothstep(.044,.094,y);
        float filGlow=1.0+.42*waveAmt*sin(x*6-t*3.2);
        light+=pearl*filament*surround*filGlow;
        regions.z=saturate(regions.z+filament);
    }
    light*=ink(abs(p.y)-.385,.033)*(.88+.46*color.w);
    light=finishMaterial(light,p,surface,px,regions,glintRegion);
    float cap=lerp(surroundFloor,1,opening);
    return float4(saturate(min(light,cap)*awake*(1-.5*clock.z)),1);
}
