
// Terminal. Living morphing ASCII/telemetry aperture + outbound text ejection.
// Shared contour helper for Terminal eye + eye-born outbound data streams.
float terminalContourEdge(float2 p, float lid, float flex, float stress, float t, float2 gaze, out float yShift, out float fullTop, out float top, out float bot, out float widthMorph, out float heightMorph) {
    float skewTilt=.14*gaze.y*gaze.x+.08*flex*sin(t*.55)+.06*stress*sin(t*3.8);
    widthMorph=.95+.07*flex*sin(t*.43)+.09*abs(gaze.x)+.06*stress;
    heightMorph=1.0+.14*flex*sin(t*.62+1.2)+.12*stress*cos(t*2.9);
    float asymPeak=.05*sin(p.x*4.2+t*.85)*flex+.06*p.x*gaze.x;
    yShift=p.y+skewTilt*p.x+asymPeak;
    float bx=abs(p.x/widthMorph);
    float arch=.380*heightMorph*pow(saturate(1-bx*bx),.62);
    fullTop=-arch;
    top=lerp(.045,fullTop,pow(lid,1.06));
    bot=lerp(.045,arch,smoothstep(.0,.86,lid));
    return max(max(top-yShift,yShift-bot),bx-.985);
}

// Persistent 1D packet stream helper (no frame-rate flickering ID resets).
// Each packet keeps its ID, glyph sequence, speed and trajectory until it leaves the screen.
// Keeps glyphs crisp, upright-readable, properly spaced and shrinking naturally with distance.
float termPacketLine(float dist, float coordAlong, float laneId, float laneSeed, float t,
                     float env, float lag, float spacing, float speed, float charsPerPkt,
                     float dirSign, float edgeDim, bool verticalGlyphs, out float leadOut, out float pktFadeOut) {
    leadOut=0.; pktFadeOut=0.;
    if(dist<-.02 || spacing<.001) return 0.;
    float s=(dist/spacing)-t*(speed/spacing)+laneSeed*17.3;
    float pktId=floor(s);
    float u=frac(s);
    float pktSeed=h2(float2(laneId+13.7,pktId*1.91+5.3));
    float pktSeed2=h2(float2(laneId*3.1+7.9,pktId+41.7));
    // Active packet density scales cleanly with launch energy (env) near the eye
    // and gently thins out as distance grows from the source.
    float distSparsity=saturate(dist*.34);
    float launchGate=lerp(env,lag,saturate(dist*.75));
    float thresh=saturate(.76-.58*launchGate+.28*distSparsity);
    float alive=smoothstep(thresh-.05,thresh+.05,pktSeed);
    if(alive<.002) return 0.;
    // Variable packet length (0.32..0.66 of spacing) — CONSTANT throughout packet life!
    float pktLen=lerp(.32,.66,pktSeed2);
    float headMask=1.-smoothstep(pktLen-.04,pktLen,u);
    float tailMask=smoothstep(.0,.035,u);
    float inPkt=headMask*tailMask;
    if(inPkt<.002) return 0.;
    // Leading cursor rides cleanly at the front of the moving packet
    float headDist=abs(u-pktLen+.022);
    float lead=exp2(-75.*headDist)*smoothstep(.0,.04,u);
    // Distance attenuation: shrink glyph box inside cell without changing character identity!
    float shrink=lerp(1.0,.48,saturate(dist*.45));
    // Center glyphs inside the lane so rows/columns feel crisp & never bleed into neighbors
    float acrossCentered=(coordAlong-.5)/max(shrink,.4)+.5;
    if(acrossCentered<.12 || acrossCentered>.88) return 0.;
    float acrossUV=(acrossCentered-.12)/.76;
    float localCharPos=(u/max(pktLen,.05))*charsPerPkt;
    float charIdx=floor(localCharPos);
    // Shrink character width inside its fixed cell slot
    float cellUCentered=(frac(localCharPos)-.5)/max(shrink,.4)+.5;
    if(cellUCentered<.14 || cellUCentered>.86) return 0.;
    float alongUV=(cellUCentered-.14)/.72;
    // Leave intentional word/token spaces so rows read as linked commands, not noise
    float tokHash=h2(float2(charIdx*2.17+pktSeed*31.3,pktId+laneId*.73));
    float isSpace=step(.80,frac(tokHash*7.13))*step(.08,u)*step(u,pktLen-.08);
    // Packet glyph is fixed per (laneId, pktId, charIdx) — stable throughout life!
    uint g=(uint)(tokHash*11.999);
    uint bits=g==0?31599u:(g==1?29647u:(g==2?1488u:(g==3?1040u:(g==4?23530u:(g==5?31727u:(g==6?29263u:(g==7?11114u:(g==8?23290u:(g==9?4681u:(g==10?10922u:31207u))))))))));
    // Upright glyph coordinates for BOTH horizontal rows and vertical columns!
    float2 gCoord=verticalGlyphs ? float2(acrossUV,dirSign>0. ? alongUV : 1.-alongUV)
                                 : float2(dirSign>0. ? alongUV : 1.-alongUV,acrossUV);
    float2 m=gCoord*float2(3.,5.);
    uint2 cc=(uint2)floor(clamp(m,0.,float2(2.99,4.99)));
    float on=float((bits>>(cc.y*3u+cc.x))&1u);
    float2 f=abs(frac(m)-.5);
    // Crisp monospaced dots/bars, thinner far from eye
    float strokeHalf=lerp(.40,.25,saturate(dist*.52));
    float aa=lerp(.09,.14,saturate(dist*.50));
    float gm=on*(1.-smoothstep(strokeHalf-.07,strokeHalf+aa,max(f.x,f.y)))*(1.-isSpace);
    // Smooth emergence directly from eye contour, gentle exponential falloff into screen edges
    float bornFade=smoothstep(-.02,.04,dist);
    float distFade=exp2(-.78*max(0.,dist));
    float pktBright=bornFade*distFade*alive*launchGate*edgeDim;
    leadOut=lead*pktBright;
    pktFadeOut=pktBright;
    return max(gm*inPkt,lead*.90)*pktBright;
}

// Same parity indexing as index_cell in animation.rs. No screen-wide slot scan.
uint terminalHead(float2 p, out uint corner) {
    uint2 tile=(uint2)clamp(p*8.+float2(32,16),0.,float2(63,31));
    corner=(tile.x&1u)+2u*(tile.y&1u);
    return tileHeads[tile.y*16u+(tile.x>>2u)][tile.x&3u];
}
float terminalRowOffset(float2 p,float pitch,float t,float flex,float stress,float glitch) {
    float row=floor(p.y/(pitch*1.5));
    float tear=saturate(glitch)*stress*step(.80,h2(float2(row,floor(t*7))))*(hashAngle(row+11.3)-.5)*.22;
    return tear+flex*.045*sin(row*.45+t*1.2)*smoothstep(.3,.9,abs(p.x));
}
float4 terminal(float2 p,float px,float lid,bool detached,float3 launch,float2 offset) {
    float flex=saturate(shape.y), life=idleLife(), stress=saturate(shape.w);
    float lag=detached?launch.y:material3.w;
    lag=lag>.0005?saturate(lag):stress;
    float gEn=saturate(detached?launch.z:effects.z);
    float mg=saturate(flex+life+stress+lag);
    float t=clock.x*step(.0001,mg);
    // Controlled silhouette morph: stretches, tilts diagonally & steps in ASCII rows
    float2 gaze=clamp(motion.xy,-1,1)*smoothstep(.006,.06,lid);
    float pitch=detached?launch.x:max(.0088,.020-.009*effects.y);
    float2 cellSize=float2(pitch,pitch*1.50);
    float rowIdx=floor(p.y/cellSize.y);
    float rHash=hashAngle(rowIdx+11.3);
    float shift=terminalRowOffset(p,pitch,t,flex,stress,gEn);
    float2 mp=p+float2(shift,0);
    // Replay the actual subpixel footprint of this one cell, including row
    // displacement. Adjacent glyphs must never leak across the cell boundary.
    float coverage=1.;
    if(detached) {
        if(any(floor((mp+offset)/cellSize)!=floor(mp/cellSize))) return 0.;
        mp+=offset;
        p+=offset;
        coverage=typeInk(mp,pitch,px,true);
        if(coverage<=.001) return 0.;
    }
    float yShift, fullTop, top, bot, widthMorph, heightMorph;
    float edge=terminalContourEdge(mp,lid,flex,stress,t,gaze,yShift,fullTop,top,bot,widthMorph,heightMorph);
    float2 b=abs(float2(mp.x/widthMorph,yShift));
    float arch=-fullTop;
    float key=h2(floor(mp/cellSize)), colKey=hashAngle(floor(mp.x/cellSize.x));
    // Subtle packet-launch flicker on click
    float rowGap=gEn*stress*step(.91,h2(float2(rowIdx,floor(t*9)+4.1)));
    float fullEdge=max(abs(yShift)-arch,b.x-.985);
    if(fullEdge>.26 || b.x>1.12) return float4(0,0,0,1);
    float scroll=flex*(.88*sin(t*.34)+.24*sin(t*.81))+stress*.28*sin(t*3.2)+life*.18*sin(t*.56);
    float lane=frac((mp.y+colKey*2-scroll*(.42+colKey))*.82);
    float code=exp2(-6.5*lane);
    // Stepped bracketed terminal border + variable indents
    float indent=step(.40,rHash)*.055*sin(rowIdx*1.7+floor(t*2)*flex);
    float rail=ink(abs(fullEdge-.052-indent)-.015,px*1.6)*step(.18,colKey)*(1-.6*rowGap);
    float ghostBar=ink(abs(fullEdge-.138)-.017,px*1.6)*step(.56,colKey)*step(.36,key);
    float header=ink(abs(yShift-fullTop+.032)-.008,px*1.8)*step(.35,h2(floor(mp/cellSize*float2(.25,1))));
    float bars=ink(fullEdge-.195,px*1.6)*step(.44,colKey)*step(.22,key)*code+.42*ghostBar+.35*header;
    float value=.78*rail+.68*bars;
    float4 rm=float4(0,0,saturate(rail+bars),0); float2 su=mp; float glint=0;
    float openMask=ink(edge,px*1.8)*smoothstep(.006,.035,lid);
    float shutter=ink(fullEdge,px*1.8)*(1-openMask);
    if(shutter>.001) {
        float shutScan=.42+.58*groove(yShift*72,.20,.09);
        float syncLine=exp2(-62*abs(yShift-top));
        float shutSeam=exp2(-70*abs(yShift-.045))*(1-smoothstep(.01,.24,lid));
        value=max(value,(.12*shutScan+.46*syncLine*(1-smoothstep(.88,1,lid))+.70*shutSeam)*shutter);
        rm.z=saturate(rm.z+shutter);
    }
    // Emit-port glow along eyelid brackets & rim where outbound data streams ignite
    float emitPower=gEn*saturate(max(stress,lag*.70))*smoothstep(.04,.16,lid);
    if(emitPower>.01) {
        float rimBand=exp2(-34.*abs(edge));
        float portH=step(.52,hashAngle(floor(p.y/.062)+3.7))*smoothstep(.52,.92,b.x);
        float portV=step(.56,hashAngle(floor(p.x/.085)+19.1))*smoothstep(.12,.38,abs(yShift));
        float portPulse=.55+.45*sin(t*4.2+floor(p.y/.062)*2.1+floor(p.x/.085)*1.7);
        float ports=rimBand*(portH+portV*.85)*portPulse*emitPower;
        value=max(value,ports*1.38);
    }
    [branch] if(openMask>.001) {
        float2 travel=float2(.44,.145);
        float ir=.404;
        float2 d=lens(mp,travel,ir);
        float r=length(d), theta=atan2(d.y,d.x+1e-7);
        // Spherical telemetry dome sclera with multi-layer data columns & scanning bar
        float2 sUV=globeUV(mp,travel*.48,1.);
        float2 gNorm=mp*float2(.88,1.22);
        float nz=sqrt(saturate(1-dot(gNorm,gNorm)));
        float domeLight=saturate(dot(float3(gNorm,nz),float3(-.22,-.28,.93)));
        float lat=groove(sUV.y*12+.15*sUV.x*sUV.x,.045,.07+px*12);
        float lon=groove(sUV.x*12+.18*sUV.y*sUV.y,.045,.07+px*12);
        float sGrid=max(lat,lon)*.44;
        float sScan=exp2(-18*abs(frac(sUV.y*.9-scroll*.35)-.5));
        float sCell=step(.34,h2(floor(sUV*float2(20,14)+float2(0,floor(scroll*4)))))*code;
        // Outbound radial data wave emerging from iris toward eyelid launch ports on click
        float launchWave=emitPower*exp2(-12.*abs(r-(.38+1.65*frac(t*.55))))*smoothstep(.25,1.4,r);
        float lidAO=smoothstep(.008,.16,-edge);
        float limbAO=1-.44*exp2(-14*max(0,r-1));
        float sclera=(.05+.24*sGrid+.30*sCell+.24*sScan+.10*key+launchWave*.46)*(.46+.58*domeLight)*lidAO*limbAO;
        // Precision circular phosphor iris + morphing reticle on stress
        float pr=.20+.64*motion.z;
        float pupil=pupilMask(d,pr,.74,px);
        float span=slitSpan(d,pr,.74,1.0);
        float spokeN=16.;
        float spoke=theta*spokeN/6.2831853+scroll*.38;
        float phase=span*7.5+wrapHash(floor(spoke),spokeN)+.14*sin(4*theta-scroll)+.12*life*sin(span*9-t*.49);
        float track=groove(phase,.16,.065+px*10);
        float data=step(.24,h2(float2(wrapHash(floor(spoke),spokeN)*17,floor(phase))))*track;
        float sweep=exp2(-6.5*frac(theta*.159155-scroll*.52));
        float ring=ink(abs(r-.925-.016*pulseLife(2.2))-.030,.014+px*2);
        float innerReticle=ink(abs(span-.09)-.022,.018+px*3);
        // Active iris crosshair launch markers (viewer sees data originates inside the eye!)
        float launchCross=emitPower*(exp2(-48.*abs(d.x))+exp2(-48.*abs(d.y)))*smoothstep(pr*.8,1.02,r)*.68;
        float microTick=0;
        [branch] if(clock.w>.64) {
            microTick=groove(theta*60/6.2831853,.09,.08+px*20)*smoothstep(.76,.80,r)*(1-smoothstep(.90,.92,r))*.52;
        }
        float limbalSep=smoothstep(.96,1.02,r)*(1-smoothstep(1.02,1.09,r));
        float iris=(.26+.74*data+.34*code+.82*sweep+1.26*ring+.72*innerReticle+microTick+.42*groove(spoke,.07,.06)+launchCross)*(1-pupil)*(1-.45*rowGap);
        iris*=1-.55*limbalSep;
        iris*=.74+.28*saturate(.55-d.x*1.5-d.y*1.3);
        iris*=lerp(.45,1,smoothstep(.004,.13,yShift-top));
        // Origin core cursor pulsing inside pupil when launching packets
        float originCore=emitPower*pupil*ink(max(abs(d.x),abs(d.y))-.095,.018)*(.65+.35*sin(t*5.5))*.95;
        float im=ink(r-1.01,.025+px*2);
        float eyeVal=lerp(sclera,iris,im)+originCore;
        float2 gl=glassUV(mp,travel,ir);
        float gArc=exp2(-68*abs(length(gl*float2(1.06,1))-.79))*smoothstep(.16,.64,-gl.y)*smoothstep(-.35,.25,-gl.x);
        glint=ink(max(abs(gl.x+.27)-.13,abs(gl.y+.41)-.055),.022);
        float2 innerUV=pupilGlassUV(d,gl,float2(.085,.092));
        float halfCell=lerp(.055,.028,shape.x);
        float inner=pupil*ink(max(abs(innerUV.x),abs(innerUV.y))-halfCell,.016)*(.84+.16*pulseLife(.6))*(1-.50*shape.x);
        eyeVal+=.88*glint+1.02*inner+.34*gArc*(1-pupil);
        glint=saturate(glint+inner+.34*gArc+originCore*.5);
        rm=float4(im*(1-pupil)*openMask,openMask*(1-im),rm.z*(1-openMask),
                  im*ink(span-.09,.045)*(1-pupil)*openMask);
        su=lerp(sUV,d*ir,im);
        value=lerp(value,eyeVal,openMask);
    }
    float glyph=detached?1.:typeInk(mp,pitch,px);
    float2 uv=abs(frac(mp/cellSize)-.5);
    float pixel=ink(max(uv.x,uv.y)-.41,.065);
    float grid=lerp(.70,.36*pixel+1.08*glyph,smoothstep(1.8,5.2,pitch/px));
    if(clock.w>.69) grid+=.15*groove(mp.y/pitch*3,.25,.11)*pixel;
    [branch] if(!detached && particleMeta.z==2. && particleMeta.x>.5) {
        uint corner;
        uint head=terminalHead(p,corner)>>16u;
        [loop] while(head!=0u) {
            uint i=head-1u;
            float2 origin=particleSlots[i*2u].zw;
            float age=particleSlots[i*2u+1u].w;
            // Keep the vacant cell aligned with the living row as it scrolls.
            if(all(floor(mp/cellSize)==floor((origin+float2(shift,0))/cellSize))) {
                value*=lerp(.06,1.,smoothstep(.035,.19,age));
                break;
            }
            head=tileLinks[i][corner]>>16u;
        }
    }
    grid=lerp(grid,1.0,saturate(glint*.68));
    float3 tint=lerp(color.rgb,float3(.86,1,.97),saturate(value-.88));
    uint bits=(uint)round(max(0,material3.z));
    float replacement=saturate(dot(rm,float4((bits&1u)!=0u?1.:0.,(bits&2u)!=0u?1.:0.,(bits&4u)!=0u?1.:0.,(bits&8u)!=0u?1.:0.)));
    replacement=lerp(replacement,(bits&16u)!=0u?1.:0.,glint)*step(.5,material0.x)*saturate(material1.w);
    float3 light=tint*value*(lerp(grid,.97,replacement)+.17*color.w)*(1-effects.x*.40*(1-key));
    return expose(finishMaterial(light,p,su,px,rm,glint)*coverage,lid);
}

// Re-evaluate the source cell only under a moving glyph. The original pose
// travels with the slot, so a blink or gaze change cannot recolor old ink.
float3 terminalEjectFX(float2 sv,float2 q) {
    float g=saturate(effects.z);
    if(g<.002) return 0.;
    float2 p=q/.56;
    float2 screenUV=sv/max(screen.xy,float2(1.,1.));
    float edgePad=min(min(screenUV.x,1.-screenUV.x),min(screenUV.y,1.-screenUV.y));
    float edgeDim=smoothstep(.0,.06,edgePad);
    [branch] if(particleMeta.z==2.) {
        if(particleMeta.x<=.5) return 0.;
        if(any(p<particleBounds.xy) || any(p>particleBounds.zw)) return 0.;
        float px=1./max(2.,.56*min(screen.x,screen.y)*eye.z);
        uint corner;
        uint head=terminalHead(p,corner)&65535u;
        float3 col=0.;
        [loop] while(head!=0u) {
            uint i=head-1u;
            head=tileLinks[i][corner]&65535u;
            float4 a=particleSlots[i*2u], b=particleSlots[i*2u+1u];
            float2 dp=(p-a.xy)/1.25;
            [branch] if(all(abs(dp)<b.x*float2(1.,.75))) {
                float4 pose=particleBirth[i*2u], state=particleBirth[i*2u+1u];
                motion.xyz=pose.xyz;
                clock.x=pose.w;
                shape.xyw=state.xyz;
                float3 source=terminal(a.zw,px,state.w,true,b.xyz,dp).rgb;
                col=max(col,source*(1.35*(1.-smoothstep(.55,1.,b.w))));
                motion=frameMotion;
                clock=frameClock;
                shape=frameShape;
            }
        }
        return col*edgeDim;
    }
    // Lightweight unbound fallback (e.g. legacy preview tools without b2 buffer bound)
    float env=smoothstep(.02,.88,shape.w)*g;
    float lag=smoothstep(.02,.88,material3.w>.0005?saturate(material3.w):shape.w)*g;
    if(max(env,lag)<.002) return 0.;
    float t=clock.x, lid=saturate(eye.w), flex=saturate(shape.y);
    float2 gaze=clamp(motion.xy,-1,1)*smoothstep(.006,.06,lid);
    float yShift, fullTop, top, bot, widthMorph, heightMorph;
    float rimDist=terminalContourEdge(p,lid,flex,shape.w,t,gaze,yShift,fullTop,top,bot,widthMorph,heightMorph);
    if(rimDist<-.05) return 0.;
    float bx=abs(p.x/widthMorph);
    float hLaneH=.058, hLaneId=floor(yShift/hLaneH), hSeed=h2(float2(hLaneId+3.7,11.1));
    float hOriginX=widthMorph*.985*sqrt(saturate(1.-pow(saturate(abs(yShift)/max(.38*heightMorph,.05)),1.62)));
    float hDist=abs(p.x)-max(.36,hOriginX-.06);
    float3 col=0.; float leadSum=0.;
    if(hSeed>saturate(.26-.22*max(env,lag)) && abs(yShift)<.48*heightMorph && hDist>-.03) {
        float lOut,pFade;
        col+=color.rgb*termPacketLine(hDist,frac(yShift/hLaneH),hLaneId*2.3,hSeed,t,env,lag,.96+.74*hSeed,.17+.16*hSeed,floor(lerp(9.,16.,hSeed)),sign(p.x),edgeDim,false,lOut,pFade);
        leadSum=max(leadSum,lOut);
    }
    float vLaneW=.072, vLaneId=floor(p.x/vLaneW), vSeed=h2(float2(vLaneId+19.1,43.7));
    float vArch=.380*heightMorph*pow(saturate(1.-bx*bx),.62);
    float vDist=abs(yShift)-max(.05,vArch-.03);
    if(vSeed>saturate(.34-.24*max(env,lag)) && bx<1.02 && vDist>-.03) {
        float lOut,pFade;
        col+=color.rgb*termPacketLine(vDist,frac(p.x/vLaneW),vLaneId*3.7+101.,vSeed,t,env,lag,.84+.68*vSeed,.13+.14*vSeed,floor(lerp(6.,11.,vSeed)),sign(yShift),edgeDim*.9,true,lOut,pFade);
        leadSum=max(leadSum,lOut*.85);
    }
    return saturate(lerp(col,float3(.88,1.,.94)*max(col.r,max(col.g,col.b)),saturate(leadSum*.8)));
}
