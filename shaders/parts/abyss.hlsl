
// Abyss. Infinite depth plunge: cold sapphire/violet multi-stratum helical chasm
// (selected from A/B comparison). Zero VHS/glitch, zero orange accretion disk.
float4 abyss(float2 p,float px,float lid) {
    float flex=saturate(shape.y), life=idleLife();
    float plunge=smoothstep(.02,.96,saturate(shape.w));
    float lagPlunge=smoothstep(.02,.96,shape.x>.0005?saturate(shape.x):plunge);
    float mg=saturate(flex+life+plunge+lagPlunge);
    float t=clock.x*step(.0001,mg);
    const float TAU=6.28318530718;
    // Uptime-invariant seamless base rotation + integrated event vortex phase
    float vortexPhase=t*(TAU/32.0)+material3.w*.85;
    float x=p.x, ax=abs(x), a=max(.0016,px);
    // Outer wave eyelid contour bends & stretches visibly under suction tension at climax!
    float suctionPull=plunge*.085*smoothstep(.95,.0,ax);
    float wave=.022*flex*sin(t*.71+6*x)+.018*pulseLife(4.1)*sin(3*x+t*.37)
              +suctionPull*sin(x*5.2+vortexPhase*.8)*sign(p.y+.001);
    float y=(p.y-.108*x+.046*sin(4*x)+wave)/(1.0+.14*plunge);
    float arch=pow(saturate(1-.94*(x/(1.0+.07*plunge))*(x/(1.0+.07*plunge))),1.24);
    float fullTop=-.382*arch*(1.0+.16*plunge), fullBot=.382*arch*(1.0+.16*plunge);
    float crease=.048+.028*arch;
    float top=lerp(crease,fullTop,pow(lid,1.08));
    float bot=lerp(crease,fullBot,smoothstep(.0,.86,lid));
    float edge=max(max(top-y,y-bot),ax-(1.0+.06*plunge));
    float fullEdge=max(max(fullTop-y,y-fullBot),ax-(1.0+.06*plunge));
    if(fullEdge>.28 || ax>1.28) return float4(0,0,0,1);
    float tide=n2(p*6.8+float2(wave,flex*cos(.59*t))*.40);
    float flow=fullEdge*24+1.5*tide+.62*sin(x*8+flex*sin(t));
    float wick=groove(flow,.078,.055+a*14)*ink(fullEdge-.21*arch,a*3.5);
    [branch] if(clock.w>.70) {
        float plume=groove(flow*2.6+.58*sin(x*22+tide*6),.058,.11+px*20);
        wick+=.52*plume*ink(fullEdge-.19*arch,.034)*smoothstep(.22,.76,tide);
    }
    float3 violet=saturate(color.rgb);
    float3 blue=lerp(violet.bgr,float3(.08,.76,1.0),.88);
    float3 deepIndigo=lerp(violet,blue,.45)*float3(.025,.040,.095);
    float3 col=lerp(violet,blue,tide)*wick*(.19+.56*tide);
    col+=blue*(.54+.36*plunge)*exp2(-44*abs(fullEdge-.042))*arch;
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
        float2 g=clamp(motion.xy,-1.,1.);
        // Stretched refractive sclera currents drawn inward toward the abyss throat
        float pullWave=plunge*.12*exp2(-1.6*max(0.,r0-.35));
        float2 sUV=globeUV(p,travel*.52,1.)-normalize(d+1e-6)*pullWave*(.55+.45*sin(r0*10.-vortexPhase*2.2));
        float2 gNorm=p*float2(.88,1.25);
        float nz=sqrt(saturate(1-dot(gNorm,gNorm)));
        float diffuse=saturate(dot(float3(gNorm,nz),float3(-.25,-.30,.92)));
        float sCur1=groove(sUV.y*9.5+1.3*tide+.48*sin(sUV.x*11.+flex+vortexPhase*.4),.075,.07+px*8);
        float sCur2=groove(sUV.y*17.-1.1*tide+.38*cos(sUV.x*14.-vortexPhase*.55),.055,.09+px*14);
        float lidAO=smoothstep(.008,.18,-edge);
        float limbAO=1.-.56*exp2(-10.*max(0.,r0-1.));
        float3 sea=lerp(deepIndigo,lerp(violet,blue,tide)*(.26+.36*diffuse),saturate(.30+.48*sCur1+.26*sCur2)*tide)*lidAO*limbAO;
        // 5-STRATUM RECEDING DEPTH TUNNEL (distinct parallax, inertia, twist & dark chasms!)
        float pr=clamp(.15+.52*motion.z,.16,.56);
        float holeR=pr*lerp(1.0,.46,lagPlunge);
        float3 tunnelCol=deepIndigo*.25;
        float strataAlpha=0.;
        // Periodically seamless angular sample coordinates (eliminates ±PI seam!)
        [loop] for(int k=0;k<5;k++) {
            float fk=float(k)/4.0; // 0 = near outer rim, 1 = deepest throat
            // Staggered inertia: outer rim reacts on plunge, deep strata trail & linger on lagPlunge!
            float lk=lerp(plunge,lagPlunge,smoothstep(.0,.95,fk));
            // Parallax overhang: deeper strata lag behind foreground gaze position
            float2 kOffset=g*float2(.08,.06)*fk*(.38+.92*lk)+float2(0,.07*fk*lk);
            float2 kd=(d+kOffset);
            float kr=length(kd);
            // Perspective suction warp: pulls radial layers deeper into throat!
            float rPersp=pow(max(kr,.02),lerp(1.0,.56,lk*fk));
            float ka=atan2(kd.y,kd.x+1e-7);
            float twist=vortexPhase*(.45+.75*fk)+lk*(1.1+2.2*fk)*log(max(kr,.08));
            // Receding Helical Chasm (5 sculpted stepped dark-gapped funnel shelves)
            float bandOut=lerp(1.00,lerp(.30,.19,lk),fk);
            float bandIn=bandOut*lerp(.74,.62,lk*.5);
            float wobble=.045*(1.-.4*fk)*sin(ka*5.+twist*1.4)+.028*cos(ka*9.-twist*.9);
            float rW=rPersp+wobble;
            float outerRim=ink(rW-bandOut,.026+px*6);
            float innerCut=ink(rW-bandIn,.028+px*6);
            float shelf=outerRim*(1.-innerCut);
            // Deeper dark chasm gap right beneath each foreground shelf lip for true depth drop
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
        // Dark receding bottom pit with subtle cold throat glow at peak plunge
        float2 dPit=d+g*float2(.07,.05)*lagPlunge+float2(0,.07*lagPlunge);
        float hole=ink(length(dPit)-holeR,.020+px*5);
        float throatRing=exp2(-28.*abs(length(dPit)-holeR*1.08))*lagPlunge*.65;
        tunnelCol+=blue*throatRing*(1.-hole);
        tunnelCol*=1.-.992*hole;
        float im=ink(r0-1.02*(1.0+.06*plunge),.06);
        float3 eyeCol=lerp(sea,tunnelCol,im);
        eyeCol+=blue*(.56+.40*plunge)*exp2(-38*abs(r0-.99*(1.0+.04*plunge)))*smoothstep(.0,.08,-edge);
        eyeCol*=lerp(.40,1.,smoothstep(.004,.14,y-top));
        // Watery refractive caustic crescent anchored strictly to FRONT glass (never sinks!)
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
    return expose(finishMaterial(col*(.72+.68*color.w)*(1.-effects.x*.32*(1.-tide)),p,su,px,rm,glint),lid);
}
