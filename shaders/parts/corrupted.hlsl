
// Distance to Corrupted's tilted eye socket perimeter (0.0 at rim, L/R/T/B).
float corruptedSocketDist(float2 p, float lid) {
    float py=p.y+.058*p.x;
    float ax=abs(p.x);
    float arch=pow(saturate(1-(min(ax,.96)/.96)*(min(ax,.96)/.96)),.64);
    float fullTop=-.370*arch, fullBot=.370*arch;
    float crease=.055+.025*arch;
    float top=lerp(crease,fullTop,pow(saturate(lid),1.08));
    float bot=lerp(crease,fullBot,smoothstep(.0,.86,saturate(lid)));
    return length(float2(max(0.,ax-.96),max(0.,max(top-py,py-bot))));
}

// Corrupted. Volumetric spherically rotating digital sclera, asymmetric low-poly
// segmented aperture, coupled shear & eye-originated outward decay eruption.
float4 corrupted(float2 p,float px,float lid) {
    float flex=saturate(shape.y), life=idleLife(), stress=saturate(shape.w);
    float gEn=saturate(effects.z);
    // Active burst driven by click stress OR periodic idle glitch envelope (clock.y)
    float active=gEn*saturate(max(stress*1.15,clock.y*1.25));
    // Strictly time-invariant when deform=0, idle=0, glitch=0, strength=0, stress=0!
    float mg=saturate(flex+life+stress+active);
    float t=clock.x*step(.0001,mg);
    // WHOLE-EYE coupled multi-phase slab deformation (shared by lids, iris, pupil & glint!)
    float slabRow=floor(p.y*22.), slabId=hashAngle(slabRow+3.1);
    float slabGate=active>.001 ? h2(float2(slabRow,floor(t*13.))) : 0.;
    float slabTear=active*step(.64-.18*active,slabGate)*(slabGate-.5)*(.26+.34*stress);
    float fineRow=floor(p.y*68.), fineId=hashAngle(fineRow+17.9);
    float fineGate=active>.001 ? h2(float2(fineRow,floor(t*21.)+5.)) : 0.;
    float fineTear=active*step(.78,fineGate)*(fineGate-.5)*.22;
    float sway=.018*life*sin(t*.85+slabRow*.5)+.026*flex*gEn*sin(t*1.6+slabRow*.9)*step(.72,slabId);
    float2 q=p+float2(slabTear+fineTear+sway,0);
    // Occasional subtle vertical column slip on heavy burst
    float colIdx=floor(q.x*18.);
    float colGate=active>.001 ? h2(float2(colIdx,floor(t*10.)+41.)) : 0.;
    q.y+=active*step(.86,colGate)*(colGate-.9)*(.24+.22*stress);
    q.y+=.058*q.x;
    float ax=abs(q.x);
    float arch=pow(saturate(1-(ax/.96)*(ax/.96)),.64);
    float fullTop=-.370*arch, fullBot=.370*arch;
    float crease=.055+.025*arch;
    float top=lerp(crease,fullTop,pow(lid,1.08));
    float bot=lerp(crease,fullBot,smoothstep(.0,.86,lid));
    float edge=max(max(top-q.y,q.y-bot),ax-.96);
    float fullEdge=max(max(fullTop-q.y,q.y-fullBot),ax-.96);
    if(fullEdge>.38 || abs(p.x)>1.35) return float4(0,0,0,1);
    float3 red=saturate(color.rgb);
    float3 cold=lerp(red.bgr,float3(.14,.95,1.0),.88);
    float3 darkBase=red*float3(.15,.07,.09);
    // Fractured local rim shards glued tightly to socket edge (no artificial dashed ellipse!)
    float2 cell=floor(q*float2(24,38));
    float key=h2(cell);
    float radialDist=length(float2(q.x*.85,q.y*1.45));
    float outward=step(.48-.18*active,key)*smoothstep(.0,.05,fullEdge)*ink(fullEdge-.19*arch-.08*active,.018);
    float shardBand=step(.54,slabId)*outward*step(.28,frac(radialDist*7.-t*1.6*step(.001,active)));
    float3 col=lerp(red,cold,step(.68,key))*(.20+.66*key)*(outward*.52+shardBand*.58)*gEn;
    float echo=ink(abs(fullEdge-.035-.05*key)-.012,px*2.2)*step(.62,fineId)*step(.54,key)*step(.22,frac(q.x*5.+slabId*3.));
    col+=lerp(red,cold,step(.46,slabId))*echo*.48;
    float4 rm=float4(0,0,saturate(outward+echo),0); float2 su=q; float glint=0;
    float openMask=ink(edge,px*2.2)*smoothstep(.006,.035,lid);
    float shutPlate=ink(fullEdge,px*2.2)*(1-openMask);
    if(shutPlate>.001) {
        float shut=1-smoothstep(.01,.26,lid);
        float scan=groove(q.y*58,.24,.09);
        float seam=exp2(-50*abs(q.y-crease));
        float lip=exp2(-62*abs(q.y-top))*(1-smoothstep(.88,1,lid));
        col=max(col,(darkBase*(.5+.5*scan)+lerp(red,cold,step(.68,slabId))*(lip*.48+seam*shut*.65))*shutPlate);
        rm.z=saturate(rm.z+shutPlate);
    }
    [branch] if(openMask>.001) {
        float2 travel=float2(.41,.148);
        float ir=.435;
        float2 d=lens(q,travel,ir);
        float r=length(d), theta=atan2(d.y,d.x+1e-7);
        // Volumetric spherically rotating digital sclera with multi-scale relief
        float3 sNorm=float3(0,0,1);
        float2 sUV=scleraSphere(q,1.06,sNorm);
        float sPatch=n2(sUV*float2(7.0,9.0)+flex*.12*float2(sin(t),cos(t)));
        // Macro curved memory-block tiles & recessed bit-wells on sphere surface
        float2 bGrid=sUV*float2(7.5,6.0);
        float2 bCell=floor(bGrid);
        float2 bF=frac(bGrid);
        float bHash=h2(bCell+1.3);
        float bEdge=min(min(bF.x,1-bF.x),min(bF.y,1-bF.y));
        float bBevel=smoothstep(.04,.16,bEdge)*lerp(.55,1.0,sNorm.z);
        float bPlate=step(.36,bHash)*bBevel;
        float bWell=step(.74,bHash)*smoothstep(.16,.24,bEdge);
        // Mid-scale curved spherical bus channels (grazing-angle AA)
        float gAA=.08+px*10./max(.32,sNorm.z);
        float sChanH=groove(sUV.y*9.5+.24*sPatch,.052,gAA)*lerp(.45,1.,sNorm.z);
        float sChanV=groove(sUV.x*8.5+.20*sin(sUV.y*6.),.045,gAA)*lerp(.45,1.,sNorm.z);
        float sChan=max(sChanH,sChanV);
        // Fine dead-pixel cavities & cyan/crimson micro-nodes
        float2 nCell=floor(sUV*float2(20.,15.));
        float sCavity=step(.78,h2(nCell+7.1));
        float sNode=step(.88,h2(nCell+2.7))*smoothstep(.20,.78,sNorm.z);
        float sCorruptBit=active*step(.86,h2(bCell+floor(t*11.)*3.7));
        // True 3D spherical lighting + cool cyan Fresnel rim + lid & limbus AO
        float3 nPert=normalize(sNorm+float3((bF.x-.5)*.22*bPlate,(bF.y-.5)*.22*bPlate,0)+float3((sPatch-.5)*.14,0,0));
        float3 lightDir=normalize(float3(-.28,-.32,.90));
        float diffuse=saturate(dot(nPert,lightDir));
        float fresnel=pow(saturate(1-sNorm.z),2.4);
        float lidAO=smoothstep(.008,.18,-edge);
        float limbAO=1-.48*exp2(-13*max(0,r-1));
        float3 tileCol=lerp(darkBase*.55,red*(.36+.46*sPatch+.20*bHash),bPlate);
        tileCol=lerp(tileCol,darkBase*.25,bWell*.75);
        tileCol*=(.34+.68*diffuse)*(1-.52*sCavity)*lidAO*limbAO;
        tileCol+=lerp(red,cold,step(.58,bHash))*(sChan*.24+sNode*.50)*lidAO;
        tileCol+=cold*fresnel*.30*lidAO;
        tileCol=lerp(tileCol,lerp(red,cold,step(.45,bHash))*1.15,sCorruptBit*.72);
        float3 sclera=tileCol;
        // Multi-scale fractured digital iris (torn/damaged/asymmetric EVEN AT REST!)
        float pr=.18+.66*motion.z;
        float2 pAxes=lerp(pr.xx,float2(.16*pr+.038,.82),shape.x);
        float2 pq=d/max(pAxes,.001);
        // True low-poly asymmetric 7-sided half-plane intersection (NO petal curves!)
        // Each half-plane: dot(pq, n_i) / d_i <= 1.0 guarantees mathematically razor-straight facets.
        float slipTick=floor(t*11.);
        float d0=.92+.24*active*step(.62,h2(float2(1.,slipTick)))*(h2(float2(11.,slipTick))-.35);
        float d1=1.06+.22*active*step(.68,h2(float2(2.,slipTick)))*(h2(float2(12.,slipTick))-.45);
        float d2=.84+.26*active*step(.60,h2(float2(3.,slipTick)))*(h2(float2(13.,slipTick))-.30);
        float d3=.98+.20*active*step(.70,h2(float2(4.,slipTick)))*(h2(float2(14.,slipTick))-.50);
        float d4=.88+.24*active*step(.64,h2(float2(5.,slipTick)))*(h2(float2(15.,slipTick))-.40);
        float d5=1.12+.22*active*step(.66,h2(float2(6.,slipTick)))*(h2(float2(16.,slipTick))-.45);
        float d6=.76+.28*active*step(.58,h2(float2(7.,slipTick)))*(h2(float2(17.,slipTick))-.25); // sharp chipped corner
        float f0=dot(pq,float2(1.000,0.000))/max(.45,d0);
        float f1=dot(pq,float2(0.556,0.831))/max(.45,d1);
        float f2=dot(pq,float2(-0.295,0.955))/max(.45,d2);
        float f3=dot(pq,float2(-0.914,0.407))/max(.45,d3);
        float f4=dot(pq,float2(-0.857,-0.515))/max(.45,d4);
        float f5=dot(pq,float2(-0.105,-0.995))/max(.45,d5);
        float f6=dot(pq,float2(0.695,-0.719))/max(.45,d6);
        float polyDist=max(max(max(f0,f1),max(f2,f3)),max(max(f4,f5),f6))-1.0;
        float pHole=ink(polyDist,.012+px*5);
        // Solid black inner core preserved even during extreme click fracture!
        float pCore=ink(max(max(max(dot(pq,float2(1.,0.)),dot(pq,float2(.556,.831))),max(dot(pq,float2(-.295,.955)),dot(pq,float2(-.914,.407)))),max(max(dot(pq,float2(-.857,-.515)),dot(pq,float2(-.105,-.995))),dot(pq,float2(.695,-.719))))-.68,.014+px*5);
        pHole=max(pHole,pCore);
        // Broken beveled facet edge & occasional sliding shard sliver
        float fSector=floor((theta/6.2831853+.5)*7.);
        float fMod=fSector-7.*floor(fSector/7.);
        float pSliver=ink(abs(polyDist-.055)-.022,.012+px*4)*step(.56,wrapHash(fMod+3.7,7.))*saturate(.32+.68*active);
        float pTick=exp2(-38.*abs(polyDist-.035))*(.38+.62*step(.45,wrapHash(fMod+11.3,7.)))*(1.-pHole);
        // Asymmetric damaged digital tile/cell iris (matching the sclera memory-tile aesthetic!)
        float segN=12.;
        float seg=floor((theta*.15915494+.5)*segN);
        float segMod=seg-segN*floor(seg/segN);
        float segHash=wrapHash(segMod+2.3,segN);
        float segHash2=wrapHash(segMod+7.9,segN);
        // Missing chunks & displaced rim blocks ALREADY present in calm state!
        float restNotch=(step(.74,segHash)*-.12+step(segHash,.22)*.075);
        float activeBlast=active*(.08+.18*stress)*(segHash-.38)*step(.38,h2(float2(segMod,floor(t*9.))));
        float2 irisD=d+normalize(d+1e-5)*(restNotch*.45+activeBlast*.35);
        float rDisp=length(irisD);
        // Stepped rectangular tile coordinate distortion inside iris
        float2 tileP=irisD+float2(step(.76,segHash)*.045*(segHash2-.5),0);
        // Multi-scale broken memory tiles inside the iris (no smooth uniform radial circle!)
        float2 iTileG1=tileP*float2(11.0,9.5);
        float2 iTileG2=tileP*float2(24.0,19.0);
        float2 iC1=floor(iTileG1), iF1=frac(iTileG1);
        float2 iC2=floor(iTileG2), iF2=frac(iTileG2);
        float iH1=h2(iC1+3.7), iH2=h2(iC2+17.1);
        float iEdge1=min(min(iF1.x,1.-iF1.x),min(iF1.y,1.-iF1.y));
        float iEdge2=min(min(iF2.x,1.-iF2.x),min(iF2.y,1.-iF2.y));
        float iPlate1=smoothstep(.04,.14,iEdge1)*step(.26,iH1);
        float iPlate2=smoothstep(.05,.16,iEdge2)*step(.38,iH2);
        float iDeadWell=step(.82,iH1)*smoothstep(.15,.25,iEdge1);
        float iDrop=(step(.84,h2(iC1+9.1))*.55+active*step(.70,h2(iC1+floor(t*11.)*3.1))*.92);
        // Elongated horizontal row-shift fault cuts across the damaged iris
        float iRowIdx=floor(d.y*16.);
        float iRowH=h2(float2(iRowIdx,floor(t*10.)*step(.001,active)+4.7));
        float iRowCut=step(.82-.22*active,iRowH);
        float iCyanCell=step(.72,iH1)*step(.40,iH2)*(.55+.45*saturate(active+.25));
        float span=saturate((rDisp-pr*.92)/max(.10,1.-pr*.92));
        float radialBreak=groove(theta*segN/6.2831853+.14*segHash,.20,.08+px*10)*.38;
        float fineFib=0.;
        [branch] if(clock.w>.62) {
            fineFib=.28*groove(theta*36./6.2831853+.22*iH1,.10,.09+px*18)*iPlate2;
        }
        float collar=exp2(-22.*abs(span-.18-.08*segHash))*(.45+.55*iPlate1);
        float limbal=smoothstep(.88,1.02,rDisp);
        float dome=.76+.26*saturate(.52-d.x*1.5-d.y*1.4);
        float irisLum=(.18+.42*iPlate1+.26*iPlate2+.28*radialBreak+fineFib+.42*collar)*dome*(1.-.68*limbal)*(1.-.85*iDeadWell)*(1.-.68*saturate(iDrop));
        // Jagged asymmetric outer iris silhouette with chipped/protruding blocky rim tiles
        float outerRim=1.0+restNotch+(iH1-.5)*.11+activeBlast+.06*iRowCut*(iRowH-.5);
        float im=ink(rDisp-outerRim,px*2.8);
        // Detached floating debris pixels right off the broken iris rim even at rest!
        float rimDebris=step(.80,iH2)*step(.02,rDisp-outerRim)*ink(rDisp-outerRim-.14,.025)*(.58+.42*active);
        float cyanLimb=exp2(-28.*abs(rDisp-outerRim+.035))*(.42+.58*step(.35,segHash));
        // Split reactive glass highlight (broken, angular, never a pasted white circle!)
        float2 gl=glassUV(q,travel,ir)+float2(slabTear*.65,0);
        float gMain=ink(max(abs(gl.x+.26)-.12,abs(gl.y+.40)-.045),px*3.5)*(1.-step(.72,h2(float2(floor(gl.y*24.),floor(t*14.))))*active);
        float gSplitR=ink(max(abs(gl.x+.26+.045*(.25+active))-.10,abs(gl.y+.40)-.035),px*3.5);
        float gSplitC=ink(max(abs(gl.x+.26-.045*(.25+active))-.10,abs(gl.y+.40)-.035),px*3.5);
        float2 innerUV=pupilGlassUV(d,gl,float2(.078,.092));
        float leftSp=pupilSpark(innerUV+float2(.022*active+.009,0),pHole,.033,5.,px);
        float rightSp=pupilSpark(innerUV-float2(.024*active+.009,0),pHole,.028,6.,px);
        float3 irisCol=lerp(red,cold,saturate(iCyanCell*.88+iRowCut*.38*active+active*.35))*irisLum+cold*.42*cyanLimb*(1.-pHole);
        irisCol+=lerp(red,cold,step(.5,fMod))*(pSliver*.88+pTick*.46);
        // Red-cyan broken-signal separation directly inside iris on click
        irisCol.r+=red.r*iRowCut*active*.38;
        irisCol.b+=cold.b*iRowCut*(.15+.45*active);
        irisCol*=1.-.995*pHole;
        irisCol+=float3(1.0,.96,.96)*.42*gMain+red*.55*gSplitR+cold*.58*gSplitC+red*.64*leftSp+cold*.70*rightSp;
        glint=saturate(gMain+max(gSplitR,gSplitC)*.6+max(leftSp,rightSp));
        float3 eyeCol=lerp(sclera,irisCol,im);
        eyeCol=max(eyeCol,lerp(red,cold,step(.45,iH2))*rimDebris*.78);
        eyeCol*=lerp(.42,1,smoothstep(.004,.14,q.y-top));
        // Coupled RGB chromatic split inside the eye during active decay (crisp crimson-cyan, no violet wash)
        if(active>.02) {
            float rgbWave=step(.58,h2(float2(slabRow,floor(t*13.))));
            eyeCol=lerp(eyeCol,float3(eyeCol.r*1.36,eyeCol.g*.22,eyeCol.b*1.18)+cold*.24*rgbWave,saturate(active*.46)*step(.36,slabId));
        }
        rm=float4(im*(1.-pHole)*openMask,openMask*(1.-im),rm.z*(1.-openMask),
                  im*ink(abs(polyDist)-.055,.045)*(1.-pHole)*openMask);
        su=lerp(sUV,irisD*ir,im);
        col=lerp(col,eyeCol,openMask);
    }
    // Source-coupled destruction: carve dark missing voids where young b2 fragments detached,
    // followed by a brief cyan/crimson wireframe reconstruction scan as the eye repairs itself!
    int pCountC=(int)round(particleMeta.x);
    [branch] if(particleMeta.z>3.5 && pCountC>0 &&
                  p.x>=particleBounds.x && p.x<=particleBounds.z &&
                  p.y>=particleBounds.y && p.y<=particleBounds.w) {
        [loop] for(int ci=0;ci<96;ci++) {
            if(ci>=pCountC) break;
            float4 sa=particleSlots[ci*2];
            float4 sb=particleSlots[ci*2+1];
            float age=sb.w;
            if(age>.42) continue;
            float2 hOrig=max(sb.xy*lerp(1.0,1.25,saturate(age*1.5)),float2(.008,.006));
            float2 dO=abs(p-sa.zw);
            if(dO.x<hOrig.x && dO.y<hOrig.y) {
                float heal=smoothstep(.16,.42,age);
                float holeK=(1.-heal)*.92;
                float onRim=step(max(hOrig.x-dO.x,hOrig.y-dO.y),px*2.6);
                float3 reconCol=lerp(cold,red,step(.5,frac(sb.z*7.1)))*onRim*(1.-heal)*.95;
                col=col*(1.-holeK)+reconCol;
            }
        }
    }
    return expose(finishMaterial(col*(.80+.20*color.w)*(1-.24*effects.x*(1-key)),p,su,px,rm,glint),lid);
}

// Multi-scale eye-originated digital debris (b2 source-coupled exact pixel fragments + compact rim fallback).
float3 corruptedOutFX(float2 sv,float2 q,float lid,float power,bool boundedCalm) {
    if(power<.001) return 0;
    float2 p=q/.56;
    float3 red=saturate(color.rgb);
    float3 cold=lerp(red.bgr,float3(.14,.95,1.0),.88);
    float2 screenUV=sv/max(screen.xy,float2(1.,1.));
    float edgeFade=smoothstep(.0,.12,min(min(screenUV.x,1.-screenUV.x),min(screenUV.y,1.-screenUV.y)));
    float3 outCol=0;
    // 1. Source-coupled detached eye fragments via b2 (inherit pixel-authentic shape & region color)
    int pCount=(int)round(particleMeta.x);
    [branch] if(particleMeta.z>3.5 && pCount>0 &&
                  p.x>=particleBounds.x-.03 && p.x<=particleBounds.z+.03 &&
                  p.y>=particleBounds.y-.03 && p.y<=particleBounds.w+.03) {
        [loop] for(int i=0;i<96;i++) {
            if(i>=pCount) break;
            float4 sa=particleSlots[i*2];
            float4 sb=particleSlots[i*2+1];
            float2 hSz=max(sb.xy,float2(.004,.003));
            float2 dp=p-sa.xy;
            if(abs(dp.x)>hSz.x*1.35 || abs(dp.y)>hSz.y*1.35) continue;
            float age=sb.w;
            float liftIn=smoothstep(.0,.05,age);
            float lifeFade=1.-smoothstep(.58,1.0,age);
            float distFade=exp2(-.52*length(p-sa.zw));
            float reg=sb.z;
            // Subtle RGB chromatic split on departing tile (proportional to fragment width, never giant!)
            float splitX=hSz.x*.28*lerp(1.3,.5,age);
            float rHit=step(abs(dp.x+splitX),hSz.x)*step(abs(dp.y),hSz.y);
            float cHit=step(abs(dp.x-splitX),hSz.x)*step(abs(dp.y),hSz.y);
            float bodyHit=step(abs(dp.x),hSz.x)*step(abs(dp.y),hSz.y);
            float3 baseCol=reg>=2.0 ? lerp(red,cold,step(.58,frac(reg*5.3)))
                          :(reg>=1.0 ? lerp(red*.75,cold*.88,step(.42,frac(reg*3.7)))
                                     : lerp(red*.92,cold*.65,step(.62,frac(reg*6.1))));
            float alpha=liftIn*lifeFade*distFade*edgeFade*saturate(.45+power*.75);
            float3 fragCol=baseCol*bodyHit*.88+red*rHit*(1.-bodyHit*.5)*.62+cold*cHit*(1.-bodyHit*.5)*.70;
            outCol=max(outCol,fragCol*alpha);
        }
    }
    // 2. Compact socket-hugged rim sparks & thin broken-signal tears (no arbitrary giant rectangles!)
    float d=corruptedSocketDist(p,lid);
    if(d<.012 || d>2.2) return outCol;
    float calmMask=boundedCalm ? (ink(d-.28,.10)*ink(abs(q.x)-.84,.04)*ink(abs(q.y)-.56,.04)) : 1.;
    if(calmMask<.002) return outCol;
    float t=clock.x*step(.0001,power);
    float env=exp2(-2.55*d)*calmMask*edgeFade;
    float hRowH=.018;
    float hRow=floor(p.y/hRowH);
    float hTick=floor(t*12.+abs(p.x)*1.6);
    float hr=h2(float2(hRow,hTick+5.1));
    if(hr>1.-saturate(power*.30*env)) {
        float fy=frac(p.y/hRowH);
        if(fy>.28 && fy<.72 && d>.03) {
            float segLen=lerp(.16,.06,saturate(d/1.6));
            float hSep=sign(p.x+.001)*.016*power*env;
            float hRed=step(.52,h2(float2(floor((p.x-hSep)/segLen),hRow+hTick)));
            float hCold=step(.52,h2(float2(floor((p.x+hSep)/segLen),hRow+hTick+3.)));
            outCol=max(outCol,(red*hRed*.70+cold*hCold*.76)*env);
        }
    }
    if(env>.06) {
        float2 sCell=floor(q/float2(.022,.014));
        float sh=h2(sCell+floor(t*13.)*4.31);
        if(sh>1.-saturate(power*.22*env)) {
            float sy=frac(q.y/.014);
            if(sy>.30 && sy<.70) {
                outCol=max(outCol,lerp(red,cold,step(.50,frac(sh*17.3)))*(.38+.46*sh)*env);
            }
        }
    }
    return outCol;
}
