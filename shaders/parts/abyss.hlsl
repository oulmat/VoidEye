
// Abyss. Infinite vertical fall through an organic cold sapphire/violet chasm.
// Zero VHS/glitch, zero wireframe grid, zero orange accretion disk, dark bottomless core.
// Every fallDepth multiplier is dyadic/integer so modulo-1024 wrapping is strictly seamless.

float2 abyssShaftCenter(float z,float fallDepth,float2 g,float bendAmp) {
    const float TAU=6.28318530718;
    float w=1.0-exp(-z*.26);
    float p1=z*.30-fallDepth*(TAU/16.0);
    float p2=z*.19-fallDepth*(TAU/32.0)+1.73;
    float2 sway=float2(sin(p1)*.58+cos(p2)*.36,cos(p1*.85+1.1)*.46+sin(p2*.9)*.28);
    return (-g*float2(.20,.14)+sway*bendAmp)*w;
}

float abyssFbm(float2 p) {
    float v=n2(p)*.58;
    v+=n2(p*2.13+float2(4.7,9.2))*.28;
    v+=n2(p*4.41+float2(11.3,3.8))*.14;
    return v;
}

float3 abyssWallSample(
    float2 v,float fov,float fallDepth,float fallSpeed,float portal,
    float2 g,float bendAmp,float waveR,float waveFade,float waveRippleFreq,
    float3 violet,float3 blue,float3 deepIndigo,float3 iceGlow,float px,
    bool detailed,
    out float outR,out float outZ,out float outWaveHit
) {
    const float TAU=6.28318530718;
    // Two-step curved shaft projection for organic bending perspective
    float r0=length(v);
    float z0=fov/(max(r0,.045)+.13);
    float2 c0=abyssShaftCenter(min(z0,12.0),fallDepth,g,bendAmp);
    float2 v1=v-c0;
    float r1=length(v1);
    float z1=fov/(max(r1,.040)+.12);
    float2 c1=abyssShaftCenter(min(z1,12.0),fallDepth,g,bendAmp);
    float2 vc=v-lerp(c0,c1,.72);

    float r=length(vc);
    float ang=atan2(vc.y,vc.x+1e-7);
    float z=fov/(max(r,.032)+.115);

    // Impact shockwave physically pinches and ripples the cavern walls (sharp crest + dark trough)
    float dWave=r-waveR;
    float crest=exp(-dWave*dWave*85.0)*waveFade;
    float trough=exp(-(dWave+.11)*(dWave+.11)*42.0)*waveFade;
    float ripple=exp(-abs(dWave)*5.2)*sin(dWave*waveRippleFreq)*waveFade*step(dWave,.22);
    float waveDisp=crest*.78-trough*.42+ripple*.32;

    // Seamless periodic angular basis (no +/-PI seam)
    float ca,sa; sincos(ang,sa,ca);
    float zWorld=z+fallDepth*1.0+waveDisp;
    // Subtle organic geological twist (never a flat 2D spiral)
    float tw=z*.08-fallDepth*(TAU/64.0)+.20*sin(z*.32-fallDepth*(TAU/32.0));
    float cTw,sTw; sincos(tw,sTw,cTw);
    float2 rotA=float2(ca*cTw-sa*sTw,ca*sTw+sa*cTw);

    // Perspective-aware longitudinal stretch intensifies with fallSpeed
    float zStretch=lerp(.95,.30,fallSpeed);
    float macroP=abyssFbm(rotA*2.35+float2(zWorld*zStretch*.25,fallDepth*.0625));
    float fineN=detailed ? n2(rotA*6.4+float2(zWorld*zStretch*.50,-fallDepth*.125)) : macroP;

    // Multi-harmonic carved cavern walls & engraved depth-pulled veins
    float lobe5=.5+.5*sin(atan2(rotA.y,rotA.x+1e-7)*5.0+.52*sin(zWorld*(TAU/16.0))+1.8*(macroP-.5));
    float lobe9=.5+.5*cos(ang*9.0-zWorld*(TAU/32.0)+.85*sin(zWorld*(TAU/32.0)));
    float relief=saturate(lobe5*.42+lobe9*.26+macroP*.32);

    // Carved longitudinal ridges and deep ink-black Abyss fissures
    float veinCoord=ang*(10.0/TAU)+.26*(macroP-.5)+.065*sin(zWorld*(TAU/16.0));
    float fissure=smoothstep(.03,.18,abs(frac(veinCoord)-.5));
    float fiberAA=max(.04,.07+px*4.0+r*.035);
    float fiber=groove(ang*(22.0/TAU)+.38*(macroP-.5)+.14*(fineN-.5),.095,fiberAA);
    float fastStreak=groove(ang*(34.0/TAU)+.24*(macroP-.5),.075,fiberAA*1.15)*fallSpeed;

    // Smooth, artifact-free overhanging strata rings (NO hard frac discontinuity!)
    float st1=frac(zWorld*.75+.28*(macroP-.5)+.10*(lobe5-.5)); // 0.75 divides 1024
    float st1Edge=sin(st1*3.14159265); // strictly 0 at both wrap ends!
    float st1Lip=pow(saturate(sin(st1*3.14159265)),10.0);
    float st1AO=lerp(.24,1.0,smoothstep(.0,.36,st1Edge));

    float st2=frac(zWorld*1.50+.20*(lobe9-.5)-.18*(macroP-.5)); // 1.50 divides 1024
    float st2Lip=pow(saturate(sin(st2*3.14159265)),14.0);
    float st2AO=lerp(.45,1.0,smoothstep(.0,.30,sin(st2*3.14159265)));

    float strataAO=st1AO*st2AO;
    float shelfGlow=st1Lip*(.62+.42*relief)+st2Lip*.34*(.5+.5*fineN);

    // Distance fog into infinite darkness (exponential, zero floor)
    float fog=exp(-z*lerp(.27,.21,portal));
    float nearMask=smoothstep(.16,.88,r);
    float depthDim=fog*(.58+.42*nearMask);

    // Cold organic Abyss palette matching resting eye (obsidian-indigo -> sapphire -> violet)
    float tintMix=saturate(.28+.50*macroP+.22*sin(zWorld*(TAU/32.0)+ang*2.0));
    float3 wallTint=lerp(blue,violet,tintMix);
    float3 obsidian=deepIndigo*(.36+.82*relief)*strataAO;

    float wallLum=(.08+.26*relief+.48*shelfGlow+.24*fiber*(.4+.6*relief)+.22*fastStreak*nearMask)*fissure*strataAO;
    float3 col=lerp(obsidian,wallTint*(.26+.98*wallLum),saturate(.14+.82*shelfGlow+.58*relief*fissure));

    // Crisp rim highlight along the engraved ridges & rushing strata lips
    float sharpRim=shelfGlow*st1Lip*smoothstep(.35,.95,relief);
    col+=lerp(blue,iceGlow,.45)*sharpRim*(.28+.34*fallSpeed)*strataAO;

    // Impact deformation wave: dark compression trough + razor-crisp ice-sapphire crest
    col*=lerp(1.0,.34,trough);
    float waveLine=(crest*(.65+.95*relief+.55*st1Lip)+max(0.0,ripple)*.28*relief);
    col+=lerp(blue,iceGlow,.68)*waveLine*.92;

    // Rare localized deep subsurface flashes deep inside the chasm (cool, controlled, never white)
    float flashCell=floor(fallDepth*.50);
    float fSeed=h2(float2(flashCell,19.37));
    float flashCycle=frac(fallDepth*.50);
    float flashGate=step(.74,fSeed)*smoothstep(.04,.14,flashCycle)*exp(-max(0.0,flashCycle-.14)*10.0);
    float flashZ=lerp(3.4,8.2,h2(float2(flashCell,43.1)));
    float flashAng=(h2(float2(flashCell,71.9))*2.0-1.0)*3.14159265;
    float angDist=abs(atan2(sin(ang-flashAng),cos(ang-flashAng)));
    float zDist=z-flashZ;
    float flash=flashGate*exp(-zDist*zDist*.55)*exp(-angDist*angDist*4.5)*smoothstep(.20,.65,portal);
    col+=lerp(violet,blue,.45)*flash*(.38+.62*relief)*(.55+.45*st1Lip);

    col*=depthDim*(1.0+.14*fallSpeed*nearMask);

    // Smoothly darken into bottomless core using the SAME curved shaft coordinate `r` (zero detached marble!)
    float coreDark=smoothstep(.10,.40,r);
    col*=coreDark*coreDark;

    outR=r;
    outZ=z;
    outWaveHit=crest;
    return col;
}

float3 abyssParticles(
    float2 v,float fallDepth,float fallSpeed,float portal,
    float2 g,float bendAmp,float3 blue,float3 violet,float3 iceGlow
) {
    const float TAU=6.28318530718;
    float3 acc=0.0;
    // 4 parallax depth lanes cycling cleanly on dyadic/integer multiples of fallDepth
    [loop] for(int lane=0;lane<4;lane++) {
        float fl=float(lane);
        float rate=float(lane+1)*.50; // 0.5, 1.0, 1.5, 2.0 (seamless mod 1024)
        float phase=frac(fallDepth*rate+fl*.27);
        float laneFade=smoothstep(.04,.20,phase)*(1.0-smoothstep(.78,.99,phase));
        float2 cLane=abyssShaftCenter(lerp(5.5,.35,phase),fallDepth,g,bendAmp);
        float2 vp=v-cLane;
        float rp=length(vp);
        float ap=atan2(vp.y,vp.x+1e-7);

        float sectors=22.0+fl*8.0;
        float aScaled=(ap/TAU+.5)*sectors;
        float cell=floor(aScaled);
        float af=frac(aScaled)-.5;

        float cycle=fmod(floor(fallDepth*rate+fl*.27),512.0);
        float h1=h2(float2(cell+fl*37.0,cycle*1.13+7.1));
        float h2v=h2(float2(cell*1.71+fl*13.0,cycle*.73+23.4));
        float present=step(.40-.20*fallSpeed,h1);

        // Exponential radial acceleration mimics debris streaking rapidly past the viewer
        float r0=(.13+.09*h2v)*exp(phase*2.95);
        float streakLen=lerp(.016,.085+.24*fallSpeed,phase)*(.50+.70*h1);
        float dr=(rp-r0)/max(streakLen,.008);
        float rMask=exp(-dr*dr*4.8);

        float jitterA=(h2v-.5)*.46;
        float angularW=lerp(.060,.030,fallSpeed)/max(rp+.20,.24);
        float da=(af-jitterA)/max(angularW,.010);
        float aMask=exp(-da*da*3.6);

        float mote=present*rMask*aMask*laneFade*smoothstep(.16,.34,rp);
        float3 pCol=lerp(lerp(blue,violet,h2v),iceGlow,saturate(.28+.48*fallSpeed*phase));
        acc+=pCol*mote*(.42+.62*fallSpeed)*lerp(.35,1.0,phase);
    }
    return acc;
}

float3 abyssOriginalEye(
    float2 p,float px,float lid,float deformAmt,float flex,float t,
    float3 violet,float3 blue,float3 deepIndigo,float2 g,
    out float4 outRm,out float2 outSu,out float outGlint,out float outTide
) {
    const float TAU=6.28318530718;
    float vortexPhase=t*(TAU/32.0);
    float x=p.x, ax=abs(x), a=max(.0016,px);
    float suctionPull=deformAmt*.085*smoothstep(.95,.0,ax);
    float wave=.022*flex*sin(t*.71+6*x)+.018*pulseLife(4.1)*sin(3*x+t*.37)
              +suctionPull*sin(x*5.2+vortexPhase*.8)*sign(p.y+.001);
    float y=(p.y-.108*x+.046*sin(4*x)+wave)/(1.0+.14*deformAmt);
    float arch=pow(saturate(1-.94*(x/(1.0+.07*deformAmt))*(x/(1.0+.07*deformAmt))),1.24);
    float fullTop=-.382*arch*(1.0+.16*deformAmt), fullBot=.382*arch*(1.0+.16*deformAmt);
    float crease=.048+.028*arch;
    float top=lerp(crease,fullTop,pow(lid,1.08));
    float bot=lerp(crease,fullBot,smoothstep(.0,.86,lid));
    float edge=max(max(top-y,y-bot),ax-(1.0+.06*deformAmt));
    float fullEdge=max(max(fullTop-y,y-fullBot),ax-(1.0+.06*deformAmt));
    if(fullEdge>.28 || ax>1.28) {
        outRm=float4(0,0,0,0); outSu=p; outGlint=0.0; outTide=0.0;
        return float3(0,0,0);
    }
    float tide=n2(p*6.8+float2(wave,flex*cos(.59*t))*.40);
    float flow=fullEdge*24+1.5*tide+.62*sin(x*8+flex*sin(t));
    float wick=groove(flow,.078,.055+a*14)*ink(fullEdge-.21*arch,a*3.5);
    [branch] if(clock.w>.70) {
        float plume=groove(flow*2.6+.58*sin(x*22+tide*6),.058,.11+px*20);
        wick+=.52*plume*ink(fullEdge-.19*arch,.034)*smoothstep(.22,.76,tide);
    }
    float3 col=lerp(violet,blue,tide)*wick*(.19+.56*tide);
    col+=blue*(.54+.36*deformAmt)*exp2(-44*abs(fullEdge-.042))*arch;
    float4 rm=float4(0,0,ink(fullEdge-.21*arch,a*3.5),0); float2 su=p; float glint=0;
    float openMask=ink(edge,a*1.8)*smoothstep(.006,.035,lid);
    float shutPlate=ink(fullEdge,a*2)*(1-openMask);
    if(shutPlate>.001) {
        float shut=1-smoothstep(.01,.26,lid);
        float ripple=groove(y*22+tide*1.4,.08,.09+a*14);
        float seam=exp2(-48*abs(y-crease));
        float lip=exp2(-60*abs(y-top))*(1-smoothstep(.88,1,lid));
        col=max(col,(deepIndigo*(.6+.4*tide)+lerp(violet,blue,tide)*(.18*ripple+.52*lip+.62*seam*shut))*shutPlate);
        rm.z=saturate(rm.z+shutPlate);
    }
    [branch] if(openMask>.001) {
        float2 travel=float2(.404,.134);
        float ir=.424;
        float2 d=lensCalm(p,travel,ir);
        float r0=length(d);
        float pullWave=deformAmt*.12*exp2(-1.6*max(0.,r0-.35));
        float2 sUV=globeUV(p,travel*.52,1.)-normalize(d+1e-6)*pullWave*(.55+.45*sin(r0*10.-vortexPhase*2.2));
        float2 gNorm=p*float2(.88,1.25);
        float nz=sqrt(saturate(1-dot(gNorm,gNorm)));
        float diffuse=saturate(dot(float3(gNorm,nz),float3(-.25,-.30,.92)));
        float sCur1=groove(sUV.y*9.5+1.3*tide+.48*sin(sUV.x*11.+flex+vortexPhase*.4),.075,.07+px*8);
        float sCur2=groove(sUV.y*17.-1.1*tide+.38*cos(sUV.x*14.-vortexPhase*.55),.055,.09+px*14);
        float lidAO=smoothstep(.008,.18,-edge);
        float limbAO=1.-.56*exp2(-10.*max(0.,r0-1.));
        float3 sea=lerp(deepIndigo,lerp(violet,blue,tide)*(.26+.36*diffuse),saturate(.30+.48*sCur1+.26*sCur2)*tide)*lidAO*limbAO;
        float pr=clamp(.15+.52*motion.z,.16,.56);
        float holeR=pr*lerp(1.0,.46,deformAmt);
        float3 tunnelCol=deepIndigo*.25;
        float strataAlpha=0.;
        [loop] for(int k=0;k<5;k++) {
            float fk=float(k)/4.0;
            float lk=deformAmt;
            float2 kOffset=g*float2(.08,.06)*fk*(.38+.92*lk)+float2(0,.07*fk*lk);
            float2 kd=(d+kOffset);
            float kr=length(kd);
            float rPersp=pow(max(kr,.02),lerp(1.0,.56,lk*fk));
            float ka=atan2(kd.y,kd.x+1e-7);
            float twist=vortexPhase*(.45+.75*fk)+lk*(1.1+2.2*fk)*log(max(kr,.08));
            float bandOut=lerp(1.00,lerp(.30,.19,lk),fk);
            float bandIn=bandOut*lerp(.74,.62,lk*.5);
            float wobble=.045*(1.-.4*fk)*sin(ka*5.+twist*1.4)+.028*cos(ka*9.-twist*.9);
            float rW=rPersp+wobble;
            float outerRim=ink(rW-bandOut,.026+px*6);
            float innerCut=ink(rW-bandIn,.028+px*6);
            float shelf=outerRim*(1.-innerCut);
            float chasmAO=smoothstep(bandIn-.01,bandIn+.11,rW);
            float armN=7.+float(k)*1.;
            float swirlA=ka+twist*.52+.55*sin(rW*7.-vortexPhase*.5);
            float2 pPer=float2(cos(ka),sin(ka));
            float fN=n2(pPer*(2.4+float(k)*.8)+float2(rW*6.5,float(k)*1.7)+tide*.4);
            float river=groove(swirlA*(armN/TAU),.24,.095);
            float fiber=groove(swirlA*(armN*3./TAU)+.55*fN,.11,.07+px*10);
            float lipEdge=exp2(-34.*abs(rW-bandOut));
            float depthDim=lerp(1.0,.22,fk*(1.-.26*lk));
            float3 sTint=lerp(blue,violet,saturate(fk*.78+.22*sin(ka*2.+twist)));
            float sLum=(.14+.42*river+.58*fiber+.62*lipEdge*(.6+.4*lk))*lerp(.24,1.0,chasmAO)*depthDim;
            float3 sCol=lerp(deepIndigo*.14,sTint*sLum,saturate(.22+.78*chasmAO));
            tunnelCol=lerp(tunnelCol,sCol,shelf*(1.-strataAlpha*.32));
            strataAlpha=saturate(strataAlpha+shelf*.82);
        }
        float2 dPit=d+g*float2(.07,.05)*deformAmt+float2(0,.07*deformAmt);
        float hole=ink(length(dPit)-holeR,.020+px*5);
        float throatRing=exp2(-28.*abs(length(dPit)-holeR*1.08))*deformAmt*.65;
        tunnelCol+=blue*throatRing*(1.-hole);
        tunnelCol*=1.-.992*hole;
        float im=ink(r0-1.02*(1.0+.06*deformAmt),.06);
        float3 eyeCol=lerp(sea,tunnelCol,im);
        eyeCol+=blue*(.56+.40*deformAmt)*exp2(-38*abs(r0-.99*(1.0+.04*deformAmt)))*smoothstep(.0,.08,-edge);
        eyeCol*=lerp(.40,1.,smoothstep(.004,.14,y-top));
        float2 gl=glassUV(p,travel,ir);
        float causticArc=exp2(-56.*abs(length(gl*float2(1.05,1.0))-.78))*smoothstep(.10,.66,-gl.y)*smoothstep(-.38,.22,-gl.x);
        float subArc=exp2(-72.*abs(length((gl+float2(.26,.34))*float2(1.0,1.18))-.16))*smoothstep(-.15,.45,-gl.y-.32);
        glint=saturate(causticArc*.95+subArc*1.15);
        eyeCol+=float3(.78,.96,1.0)*glint*(.78+.22*pulseLife(1.7));
        rm=float4(im*(1.-hole)*openMask,openMask*(1.-im),rm.z*(1.-openMask),
                  im*ink(abs(length(dPit)-holeR)-.04,.035)*(1.-hole)*openMask);
        su=lerp(sUV,d*ir,im);
        col=lerp(col,eyeCol,openMask);
    }
    outRm=rm; outSu=su; outGlint=glint; outTide=tide;
    return col*(.72+.68*color.w)*(1.-effects.x*.32*(1.-tide));
}

float4 abyss(float2 p,float px,float lid) {
    float flex=saturate(shape.y), life=idleLife();
    float portal=saturate(shape.w);
    float fallSpeed=saturate(shape.x);
    float brakeTension=clock.y<-.0005?saturate(-clock.y):0.0;
    float impactU=clock.y>.0005?saturate(clock.y):0.0;
    float fallDepth=material3.w;
    bool activeFall=portal>.002 || fallSpeed>.002 || brakeTension>.002 || impactU>.002;
    float mg=saturate(flex+life+portal+fallSpeed+brakeTension+impactU);
    float t=clock.x*step(.0001,mg);
    const float TAU=6.28318530718;

    float3 violet=saturate(color.rgb);
    float3 blue=lerp(violet.bgr,float3(.08,.76,1.0),.88);
    float3 deepIndigo=lerp(violet,blue,.45)*float3(.025,.040,.095);
    float3 iceGlow=lerp(blue,float3(.76,.94,1.0),.72);
    float2 g=clamp(motion.xy,-1.,1.);

    // Exact original Abyss eye fast-path (unchanged silhouette, 5-stratum chasm & optics).
    if(!activeFall) {
        float4 rm0; float2 su0; float glint0; float tide0;
        float3 col0=abyssOriginalEye(p,px,lid,0.0,flex,t,violet,blue,deepIndigo,g,rm0,su0,glint0,tide0);
        return expose(finishMaterial(col0,p,su0,px,rm0,glint0),lid);
    }

    // ---- ACTIVE INFINITE FALL ----
    // Dynamic maximum screen radius ensures zero clipping on any aspect ratio, eye pos, or size.
    float scalePx=max(2.0,min(screen.x,screen.y)*eye.z);
    float2 cornerPx=max(eye.xy*screen.xy,(1.0-eye.xy)*screen.xy);
    float maxScreenR=length(cornerPx)/(.56*scalePx);

    float openT=smoothstep(.0,.52,portal);
    float swallowT=smoothstep(.36,.96,portal);
    float portalR=lerp(.95,maxScreenR*1.24,pow(max(swallowT,.0001),1.55));

    float yStretch=1.0+.82*openT+.48*swallowT;
    float xStretch=1.0+.28*openT+.24*swallowT;

    // Smooth blend between the exact original Abyss eye and the infinite-fall tunnel.
    float tunnelMix=smoothstep(.06,.62,portal);
    float eyeDeform=smoothstep(.0,.48,portal);
    float eyeScale=1.0+.42*smoothstep(.04,.60,portal);

    // Early black return safely clears stretched eyelids, original eye tips, and portal rim.
    float rRaw=length(p);
    float safeBound=max(portalR,max(1.38*xStretch,1.38*eyeScale))+.52;
    if(portal<.92 && rRaw>safeBound) return float4(0,0,0,1);

    // Exact original Abyss eye (used during opening & recovery; skipped at full immersion).
    float3 origCol=0.0; float4 origRm=0.0; float2 origSu=p; float origGlint=0.0; float origTide=0.0;
    [branch] if(tunnelMix<.999) {
        origCol=abyssOriginalEye(p/eyeScale,px/eyeScale,lid,eyeDeform,flex,t,violet,blue,deepIndigo,g,origRm,origSu,origGlint,origTide);
        if(tunnelMix<=.001) {
            return expose(finishMaterial(origCol,p,origSu,px,origRm,origGlint),lid);
        }
    }

    float a=max(.0016,px);
    float angRaw=atan2(p.y,p.x+1e-7);
    float2 pDir=float2(cos(angRaw),sin(angRaw));
    float vortexBase=t*(TAU/32.0)+fallDepth*(TAU/32.0);

    // Organic stretched eyelid contour morphing smoothly into a billowing portal mouth
    float x=p.x;
    float wave=.022*flex*sin(t*.71+6*x)+.018*pulseLife(4.1)*sin(3*x+t*.37);
    float y=(p.y-.108*x+.046*sin(4*x)+wave)/yStretch;
    float xs=x/xStretch;
    float arch=pow(saturate(1.0-.94*xs*xs),1.24);
    float fullTop=-.382*arch*(1.0+.26*openT), fullBot=.382*arch*(1.0+.26*openT);
    float crease=.048+.028*arch;
    float top=lerp(crease,fullTop,pow(lid,1.08));
    float bot=lerp(crease,fullBot,smoothstep(.0,.86,lid));
    float eyeEdge=max(max(top-y,y-bot),abs(xs)-1.0);

    float rimN=n2(pDir*3.2+float2(fallDepth*.125,vortexBase*.15));
    float rimNoise=(.055*sin(angRaw*5.0+vortexBase*.9)+.038*cos(angRaw*9.0-fallDepth*(TAU/16.0))+.045*(rimN-.5))*(1.0-.35*swallowT);
    float circleEdge=(rRaw-portalR+rimNoise*.85);

    float morphW=smoothstep(.16,.62,portal);
    float portalEdge=lerp(eyeEdge,circleEdge,morphW);
    float portalMask=lerp(ink(portalEdge,.045+a*3.0),1.0,smoothstep(.90,.98,portal));

    // Outer organic wispy tendrils trailing off the expanding eye/portal lip
    float rimBand=exp2(-26.0*abs(portalEdge-.022))*(1.0-smoothstep(.88,.98,portal));
    float tide=n2(p*6.2+float2(fallDepth*.0625,flex*.3));
    float outerTendril=groove(portalEdge*18.0+1.4*tide+.55*sin(angRaw*6.0-fallDepth*(TAU/32.0)),.085,.065+a*12.0)*ink(portalEdge-.26,.04+a*4.0)*(1.0-smoothstep(.86,.97,portal));
    float3 col=lerp(violet,blue,tide)*outerTendril*(.24+.58*tide);
    col+=lerp(blue,iceGlow,.35)*(.68+.38*portal)*rimBand;

    // Perspective compression for braking tension and impact shockwave
    float impactStrength=saturate(.28+.72*smoothstep(.08,.92,portal));
    float impactCompress=impactU>0.0
        ? impactStrength*(exp(-3.8*impactU)*(.30+.70*smoothstep(.0,.07,impactU))-.24*exp(-4.8*impactU)*sin(impactU*15.0))*(1.0-smoothstep(.86,1.0,impactU))
        : 0.0;
    float totalCompress=.28*brakeTension+impactCompress;
    float fov=lerp(1.18,2.42,portal)*(1.0-.36*totalCompress);

    float waveR=lerp(.08,maxScreenR*1.38,pow(max(impactU,.0001),.72));
    float waveFade=impactU>0.0
        ? impactStrength*(1.0-smoothstep(.76,1.0,impactU))*smoothstep(.0,.05,impactU)
        : 0.0;
    float waveRippleFreq=lerp(28.0,17.0,impactU);
    float bendAmp=lerp(.05,.13,portal)*(1.0-.35*brakeTension);

    float2 vBase=p*(1.0-.16*portal*(1.0-swallowT));

    float3 tunnelCol=0.0;
    float outR=0.0, outZ=0.0, outWave=0.0;
    float glint=0.0;
    float4 rmOut=float4(0,0,rimBand,0);
    float3 finalCol=col*(.72+.68*color.w)*(1.-effects.x*.32*(1.-tide));
    float2 finalSU=p;
    [branch] if(portalMask>.001) {
        tunnelCol=abyssWallSample(
            vBase,fov,fallDepth,fallSpeed,portal,g,bendAmp,
            waveR,waveFade,waveRippleFreq,
            violet,blue,deepIndigo,iceGlow,px,true,
            outR,outZ,outWave
        );

        // Tight, clean local radial motion blur: stronger on fast outer walls, crisp near center
        [branch] if(fallSpeed>.08 && clock.w>.45) {
            float blurAmt=smoothstep(.20,1.25,outR)*fallSpeed*(.028+.028*swallowT);
            float3 blurAcc=tunnelCol*1.65;
            float wSum=1.65;
            [loop] for(int bi=1;bi<=3;bi++) {
                float fb=float(bi)/3.0;
                float br,bz,bw;
                float3 bs=abyssWallSample(
                    vBase*(1.0+blurAmt*fb),
                    fov,fallDepth,fallSpeed,portal,g,bendAmp,
                    waveR,waveFade,waveRippleFreq,
                    violet,blue,deepIndigo,iceGlow,px,false,
                    br,bz,bw
                );
                float wb=exp(-fb*fb*1.8)*.75;
                blurAcc+=bs*wb;
                wSum+=wb;
            }
            tunnelCol=blurAcc/wSum;
        }

        // 3 carved dark overhanging chasm strata rushing exponentially outward (strong depth parallax)
        float overhangLight=0.0;
        float overhangShade=1.0;
        float3 overhangTint=blue;
        [loop] for(int j=0;j<3;j++) {
            float fj=float(j);
            float u=frac(fallDepth*.25+fj/3.0); // 0.25 divides 1024 seamlessly
            float rShell=.14*exp(u*3.22);
            float shellFade=smoothstep(.06,.20,u)*(1.0-smoothstep(.80,.98,u));
            float2 cS=abyssShaftCenter(lerp(5.2,.30,u),fallDepth,g,bendAmp);
            float2 vs=vBase-cS;
            float rs=length(vs);
            float angs=atan2(vs.y,vs.x+1e-7);
            float jSeed=fj*2.0943951;
            float rimJ=n2(float2(cos(angs),sin(angs))*3.1+float2(fj*4.1,fallDepth*.0625))-.5;
            float shapeRim=.065*sin(angs*5.0+jSeed-fallDepth*(TAU/32.0))
                          +.042*cos(angs*8.0-jSeed*1.3+fallDepth*(TAU/64.0))
                          +.055*rimJ;
            float distS=rs-(rShell+shapeRim*rShell*.85);
            // Dark cavern occlusion shadow behind each jagged overhang + thin cold grazing rim
            float underAO=lerp(.24,1.0,smoothstep(-.14*rShell,.08*rShell,distS));
            float rimT=exp2(-26.0*abs(distS)/max(rShell*.18,.032))*shellFade;
            float edgeVar=.42+.58*saturate(.5+.5*sin(angs*5.0+fallDepth*(TAU/16.0)+jSeed)+.4*rimJ);
            overhangShade*=lerp(1.0,underAO,shellFade*.72);
            float addL=rimT*(.24+.42*fallSpeed)*edgeVar*lerp(.35,1.0,u);
            overhangLight+=addL;
            overhangTint=lerp(overhangTint,lerp(violet,iceGlow,.34*u+.26*fallSpeed),saturate(addL));
        }
        tunnelCol=tunnelCol*overhangShade+overhangTint*overhangLight;

        // Accelerating streams of fine cold particles & radial speed streaks
        float3 motes=abyssParticles(vBase,fallDepth,fallSpeed,portal,g,bendAmp,blue,violet,iceGlow);
        tunnelCol+=motes;

        // Unified bottomless core falloff along the SAME curved shaft coordinate `outR` (never detached!)
        float coreFalloff=smoothstep(.085,.34+.06*portal,outR);
        tunnelCol*=coreFalloff*coreFalloff;

        // Subtle braking vignette
        tunnelCol*=1.0-.18*brakeTension*smoothstep(.25,1.3,outR);
        finalCol=lerp(col,tunnelCol,portalMask)*(.78+.64*color.w)*(1.0-effects.x*.20*(1.0-smoothstep(.1,.7,portal)));
        finalSU=vBase;
        rmOut=float4(portalMask*coreFalloff,0,rimBand*(1.0-portalMask),outWave*portalMask);
    }

    // Composite exact original Abyss eye into the infinite-fall tunnel during opening/recovery.
    finalCol=lerp(origCol,finalCol,tunnelMix);
    rmOut=lerp(origRm,rmOut,tunnelMix);
    finalSU=lerp(origSu,finalSU,tunnelMix);
    glint=origGlint*(1.0-tunnelMix);

    return expose(finishMaterial(finalCol,p,finalSU,px,rmOut,glint),lid);
}
