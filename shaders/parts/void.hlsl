
// Void. Astronomical black hole (Gargantua relativistic tilt, selected from A/B comparison).
// No biological eyelids or blinking. Moves as a cohesive 3D object following the cursor.
// Dark unobtrusive cosmic backdrop with gravitational lensing & multi-size orbital particles.
// All orbital phases are uptime-invariant (base exact-period omega + integrated material3.w).
float3 voidPlasmaColor(float temp) {
    float t=saturate(temp);
    float3 deep=float3(.34,.045,.008);
    float3 ember=float3(.88,.24,.025);
    float3 mid=float3(1.00,.58,.10);
    float3 hot=float3(1.00,.93,.70);
    if(t<.34) return lerp(deep,ember,t/.34);
    if(t<.70) return lerp(ember,mid,(t-.34)/.36);
    return lerp(mid,hot,(t-.70)/.30);
}
float3 voidRestColor(float temp, float3 chalk) {
    // At rest: deep slate-silver with faint cold-white starlight & whisper of warmth in inner ring
    float t=saturate(temp);
    float3 dimC=chalk*float3(.20,.21,.25);
    float3 midC=chalk*float3(.60,.59,.62);
    float3 hiC=lerp(chalk,float3(1.0,.96,.88),.35);
    return t<.5 ? lerp(dimC,midC,t*2.) : lerp(midC,hiC,(t-.5)*2.);
}
float4 voidPlate(float2 p,float px,float lid) {
    if(clock.z>=.995 || lid<.006) return float4(0,0,0,1);
    float flex=saturate(shape.y), life=idleLife();
    float collapse=smoothstep(.02,.96,saturate(shape.w));
    float surge=smoothstep(.02,.96,shape.x>.0005?saturate(shape.x):collapse);
    float plasmaWarmth=smoothstep(.03,.76,max(collapse,surge*.92));
    float mg=saturate(flex+life+collapse+surge);
    float t=clock.x*step(.0001,mg);
    float3 chalk=saturate(color.rgb);
    float a=max(.0014,px);
    // Integrated event phase from animation.rs + exact integer-revolution base omega (TAU/16).
    // NEVER multiplies t by collapse — completely uptime-invariant!
    const float TAU=6.28318530718;
    const float VOID_OMEGA=TAU/16.0;
    float spin=t*VOID_OMEGA+material3.w*.92+collapse*.55;
    float infall=t*(1.0/8.0)+material3.w*.30+surge*.38;
    // Cohesive 3D whole-object tracking following cursor in every direction
    float2 g=clamp(motion.xy,-1.,1.);
    float depth=saturate(geometry.x+.15);
    float2 bhCenter=g*float2(.48,.28);
    float2 rel=p-bhCenter;
    float rRaw=length(rel);
    float fadeSleep=1.-smoothstep(.76,.995,clock.z);
    // Very dark procedural cosmic dust & sparse micro-stars (desktop-friendly low luminance!)
    // Inverse mapping: sample farther out to pull stars inward. The radial
    // gradient gives compression and differential rotation, even in the far sky.
    float impulse=smoothstep(.0,.98,clock.y)*smoothstep(.0,.32,shape.w);
    float field=(.045+.955*impulse)*(.72+.28*depth)/(1.+.64*rRaw*rRaw);
    float twist=field*.48;
    float snLens,csLens; sincos(twist,snLens,csLens);
    float2 ray=rel*csLens+float2(rel.y,-rel.x)*snLens;
    float einsteinR=(.19+.11*collapse)*depth;
    float lensPull=(einsteinR*einsteinR)/(rRaw*rRaw+.065);
    float skyRadius=rRaw*(1.+.63*field)-min(.42,lensPull*(.42+.85*collapse)*(1.-impulse));
    float2 lensedSky=bhCenter+ray*(skyRadius/max(rRaw,.0001));
    // Subtle dark nebula wisps (luminance strictly <= ~15/255 in far field)
    float wisp1=n2(lensedSky*float2(1.45,2.1)+float2(2.7,1.3)+float2(sin(t*TAU/64.),cos(t*TAU/64.))*.18*mg);
    float wisp2=n2(lensedSky*float2(3.1,4.2)-float2(1.9,3.4)+wisp1*1.4);
    float dustMask=smoothstep(.40,.84,wisp1*.62+wisp2*.38);
    float nearBoost=exp2(-1.35*max(0.,rRaw-.45));
    float farDim=saturate(1.-smoothstep(1.45,3.05,length(p*float2(.72,1.0))));
    float3 bgCol=chalk*float3(.024,.026,.036)*dustMask*(.48+.95*nearBoost)*farDim;
    bgCol+=voidPlasmaColor(.24)*plasmaWarmth*exp2(-2.2*max(0.,rRaw-.48))*dustMask*.065*farDim;
    // Sparse pinpoint micro-stars deflected around the black hole by gravitational lensing
    [branch] if(clock.w>.42) {
        float2 starCell=floor(lensedSky*26.);
        float sh=h2(starCell+13.7);
        if(sh>.968) {
            float2 sf=frac(lensedSky*26.)-.5-(float2(h2(starCell+3.1),h2(starCell+9.7))-.5)*.45;
            // Tangential arcs trace the warped ray while retaining a pinpoint core.
            float2 tangent=float2(-ray.y,ray.x)/max(.001,rRaw);
            sf-=tangent*(dot(sf,tangent)*.72*field);
            float starD=length(sf);
            float twinkle=.72+.28*sin(t*(TAU/4.0)+sh*31.4);
            float mag=pow(saturate((sh-.968)/.032),1.4)*twinkle;
            // Stars near the Einstein radius brighten & stretch tangentially
            float amp=1.0+1.8*exp2(-9.*abs(rRaw-einsteinR*2.0));
            float starVal=exp2(-160.*starD*starD)*mag*amp*(.52+.48*field)*farDim;
            bgCol+=lerp(chalk,float3(.82,.88,1.0),frac(sh*17.))*starVal;
        }
        // Second fainter deeper micro-star layer
        float2 starCell2=floor(lensedSky*48.+7.3);
        float sh2=h2(starCell2+29.1);
        if(sh2>.974 && rRaw>.26) {
            float2 sf2=frac(lensedSky*48.+7.3)-.5;
            float s2=exp2(-210.*dot(sf2,sf2))*pow(saturate((sh2-.974)/.026),1.2)*.26*farDim;
            bgCol+=chalk*s2;
        }
    }
    // Fast early-out outside black hole gravitational influence (keeps 1080p GPU cheap!)
    if(rRaw>1.65) {
        return float4(saturate(bgCol*smoothstep(.006,.22,lid)*fadeSleep),1);
    }
    // Dynamic event horizon scale: shrinks & deepens into dramatic singularity on click!
    float baseH=clamp(.16+.24*motion.z,.18,.31);
    float horizonR=lerp(baseH,baseH*.66,collapse*.88);
    // Perspective roll & viewing pitch follow cursor position coherently
    float roll=-.22+g.x*.16*depth+.035*sin(t*VOID_OMEGA*.5)*flex;
    float cs,sn; sincos(roll,sn,cs);
    float2 rotD=float2(rel.x*cs+rel.y*sn,-rel.x*sn+rel.y*cs);
    // Gravitational coordinate compression around the black hole cavity (stronger on singularity collapse!)
    float r0=max(length(rotD),.0008);
    float ang=atan2(rotD.y,rotD.x+1e-7);
    float bendStrength=(.028+.055*collapse+.025*surge)*depth;
    float radialPull=1.-min(.44,bendStrength/(r0*r0+.032));
    float2 lensedD=rotD*radialPull;
    // Gargantua relativistic tilt: bold inclined disk, strong top/bottom Einstein arches
    float tilt=clamp(.22+.12*g.y*depth+.05*collapse+.025*sin(t*VOID_OMEGA*.5)*flex,.12,.42);
    float outerDisk=lerp(1.02,1.24,surge*.65+collapse*.35);
    float archGain=1.22;
    float photonSharp=144.;
    float2 diskP=float2(lensedD.x,lensedD.y/tilt);
    float diskR=length(diskP);
    float diskA=atan2(diskP.y,diskP.x+1e-7);
    float logR=log(max(diskR,.07));
    // Smooth swirling spiral plasma filaments (no wind-up aliasing, bounded pitch)
    float p1=diskA+logR*2.7-spin*.95;
    float p2=diskA+logR*1.8-spin*1.55+1.7;
    float2 o1=float2(cos(p1),sin(p1));
    float2 o2=float2(cos(p2),sin(p2));
    float nA=n2(o1*1.45+float2(diskR*2.8,1.7));
    float nB=n2(o2*2.25+float2(diskR*4.2,4.1));
    float turb=saturate(.56*nA+.44*nB);
    float bandA=sin(p1*2.0+nA*3.1+diskR*4.5)*.5+.5;
    float bandB=sin(p2*3.0+nB*2.6+diskR*7.2)*.5+.5;
    float fil=pow(saturate(.55*bandA+.45*bandB),1.55)*(.45+.55*turb);
    float dustLane=smoothstep(.46,.84,n2(o2*1.85+float2(diskR*3.4-nA*.85,2.9)));
    // Soft radial accretion envelope with luminous inner edge plunging near ISCO
    float innerEdge=smoothstep(horizonR*1.04,horizonR*1.26,diskR);
    float outerFade=1.-smoothstep(horizonR*2.0,outerDisk,diskR);
    float diskEnv=innerEdge*outerFade*exp2(-1.65*max(0.,diskR-horizonR*1.24));
    // Relativistic Doppler beaming: approaching side (-rotD.x) blazes much brighter & hotter!
    float dopplerDir=g.x*.18-1.0;
    float doppler=.24+1.16*pow(smoothstep(-.92,.78,rotD.x*dopplerDir),1.30);
    // Volumetric rest appearance (clearly an inclined 3D black hole even calm, never a flat icon!)
    float restGlow=.52+.48*plasmaWarmth;
    float diskDensity=diskEnv*(.22+.60*turb+.88*fil)*(1.-.56*dustLane);
    float diskLum=diskDensity*doppler*(.62+1.26*max(collapse,surge*.95))*restGlow;
    float diskTemp=saturate(.12+.52*fil+.36*doppler*smoothstep(horizonR*2.5,horizonR*1.04,diskR));
    // Real 3D occlusion: front half (rotD.y > 0) crosses in front of the black horizon shadow!
    float frontMask=smoothstep(.018,.11,rotD.y);
    float backMask=1.-frontMask;
    // Upper & lower gravitationally lensed Einstein arches wrapping tightly over the shadow
    float lPhase=ang-spin*.58;
    float2 lOrb=float2(cos(lPhase),sin(lPhase));
    float lN=n2(lOrb*1.75+float2(r0*3.6,2.4));
    float lWisp=sin(lPhase*3.0+r0*7.5+lN*2.9)*.5+.5;
    float lFil=pow(lWisp,1.45)*(.46+.54*lN);
    float uRad=horizonR*(1.15+.09*smoothstep(-.25,.95,-rotD.y))+.026*(lN-.5)+.03*collapse*smoothstep(.0,1.,-rotD.y);
    float lRad=horizonR*(1.11+.06*smoothstep(.0,.95,rotD.y))+.022*(lN-.5);
    float archW=lerp(28.,18.,surge*.6);
    float upperArc=smoothstep(-.08,.40,-rotD.y)*exp2(-archW*abs(r0-uRad))*(.42+.90*lFil)*exp2(-4.8*max(0.,r0-uRad));
    float lowerArc=smoothstep(.06,.42,rotD.y)*exp2(-(archW+8.)*abs(r0-lRad))*(.30+.78*lFil)*exp2(-6.0*max(0.,r0-lRad));
    float upperBridge=smoothstep(-.03,.28,-rotD.y)*exp2(-56.*abs(r0-horizonR*1.06))*(.55+.55*lN);
    float arcLum=(upperArc+upperBridge*.92+.68*lowerArc)*doppler*archGain*(.48+1.18*max(collapse,surge*.9))*restGlow;
    float arcTemp=saturate(.22+.52*lFil+.30*doppler);
    // Crisp asymmetric photon ring right outside the event horizon
    float crescentBias=.65+.45*doppler;
    float photonRing=exp2(-photonSharp*abs(r0-horizonR*1.028))*crescentBias*(.86+.48*collapse+.12*pulseLife(1.4));
    // Secondary faint Einstein deflection halo around entire gravitational well
    float einsteinGlow=exp2(-12.*abs(r0-einsteinR*1.65))*plasmaWarmth*.24;
    // O(1) Multi-size gravitational particles with short tangential motion trails & depth occlusion!
    float pBack=0., pFront=0., pWarm=0.;
    [branch] if(clock.w>.38 && r0>horizonR*.92 && r0<1.55) {
        // Apply the same tidal field to orbital coordinates only. The disk,
        // horizon and luminous shell retain their authored shape and timing.
        float orbitPull=1.+field*.34;
        // Family 1: Equatorial heated debris clumps (varied size, tangential velocity streaks, front/back)
        float f1Bands=10.;
        float f1R=diskR*orbitPull+infall*.55;
        float f1Band=floor(f1R*f1Bands);
        float f1Rad=max((f1Band+.5)/f1Bands,.22);
        float f1Count=16.;
        float f1A=diskA-twist-spin*(.85/pow(f1Rad,1.25));
        float f1Sec=floor(f1A*f1Count/TAU);
        float f1Id=wrapHash(f1Sec+f1Band*19.3,f1Count*f1Bands);
        if(f1Id>.58 && diskR>horizonR*1.05 && diskR<outerDisk*1.12) {
            float szSeed=h2(float2(f1Band+7.1,fmod(abs(f1Sec),f1Count)+3.7));
            float pSz=lerp(.09,.28,szSeed);
            // Faster inward motion lengthens tangential trail!
            float trailStretch=lerp(1.0,.36,smoothstep(horizonR*2.4,horizonR*1.08,diskR)*(0.55+0.45*surge));
            float dr=(frac(f1R*f1Bands)-.5);
            float da=(frac(f1A*f1Count/TAU)-.5)*trailStretch;
            float fade=smoothstep(horizonR*1.05,horizonR*1.25,diskR)*(1.-smoothstep(outerDisk*.86,outerDisk*1.12,diskR));
            float pDot=exp2(-18.*(dr*dr+da*da)/max(pSz*pSz,.006))*fade*(.60+1.15*surge)*(.45+.75*doppler);
            pBack+=pDot*backMask;
            pFront+=pDot*frontMask;
            pWarm=max(pWarm,smoothstep(horizonR*2.2,horizonR*1.12,diskR));
        }
        // Family 2: Inclined polar halo shards sweeping across front & behind shadow
        [branch] if(clock.w>.52) {
            float2 incD=float2(rotD.x*.82-rotD.y*.57,rotD.x*.57+rotD.y*.82);
            float2 incP=float2(incD.x,incD.y/.40);
            float incR=length(incP);
            float incA=atan2(incP.y,incP.x+1e-7);
            float iBands=8.;
            float iR=incR*orbitPull+infall*.38;
            float iBand=floor(iR*iBands);
            float iRad=max((iBand+.5)/iBands,.24);
            float iCount=14.;
            float iA=incA-twist+spin*(.72/pow(iRad,1.15))+1.4;
            float iSec=floor(iA*iCount/TAU);
            float iId=wrapHash(iSec+iBand*13.7,iCount*iBands);
            if(iId>.66 && incR>horizonR*1.12 && incR<1.26) {
                float sz=lerp(.10,.24,h2(float2(iBand+31.3,fmod(abs(iSec),iCount)+17.1)));
                float dr=frac(iR*iBands)-.5;
                float da=(frac(iA*iCount/TAU)-.5)*lerp(.85,.42,surge);
                float fade=smoothstep(horizonR*1.12,horizonR*1.32,incR)*(1.-smoothstep(.92,1.26,incR));
                float iDot=exp2(-22.*(dr*dr+da*da)/max(sz*sz,.008))*fade*(.55+.95*surge);
                float iFront=smoothstep(.02,.14,incD.y);
                pBack+=iDot*(1.-iFront);
                pFront+=iDot*iFront;
                pWarm=max(pWarm,.62*smoothstep(horizonR*2.1,horizonR*1.16,incR));
            }
        }
        // Family 3: Outer infalling cosmic motes curving into gravitational well (high quality LOD)
        [branch] if(clock.w>.68) {
            float mBands=7.;
            float mR=r0*orbitPull+infall*.45;
            float mBand=floor(mR*mBands);
            float mCount=18.;
            float mA=ang-twist-spin*(.50/max(r0,.32));
            float mSec=floor(mA*mCount/TAU);
            float mId=wrapHash(mSec+mBand*23.1,mCount*mBands);
            if(mId>.72 && r0>horizonR*1.30 && r0<1.52) {
                float dr=frac(mR*mBands)-.5;
                float da=(frac(mA*mCount/TAU)-.5)*lerp(.95,.46,collapse);
                float mFade=smoothstep(horizonR*1.30,horizonR*1.58,r0)*(1.-smoothstep(1.20,1.52,r0));
                float mDot=exp2(-28.*(dr*dr+da*da)/.036)*mFade*(.45+.95*surge);
                pBack+=mDot*.85;
            }
        }
    }
    // Compose color palette: monochrome-cool silver at rest -> blazing relativistic plasma on singularity click!
    float3 diskCol=lerp(voidRestColor(diskTemp,chalk),voidPlasmaColor(diskTemp),plasmaWarmth)*diskLum;
    float3 arcCol=lerp(voidRestColor(arcTemp,chalk),voidPlasmaColor(arcTemp),plasmaWarmth)*arcLum;
    float3 photonTint=lerp(lerp(chalk,float3(.90,.94,1.0),.4),voidPlasmaColor(.92),plasmaWarmth*.88);
    float3 partCol=lerp(lerp(chalk,float3(1.,.96,.90),.3),voidPlasmaColor(.52+.46*pWarm),plasmaWarmth);
    float coreHalo=exp2(-7.5*max(0.,r0-horizonR*1.04))*max(.14,plasmaWarmth)*(.10+.18*nA);
    // Deep pitch-black event horizon cavity with crisp anti-aliased edge
    float shadow=ink(r0-horizonR,a*2.6);
    float innerCore=ink(r0-horizonR*.78,a*2.2);
    float3 bhCol=bgCol;
    bhCol+=backMask*diskCol*1.05;
    bhCol+=arcCol*.92;
    bhCol+=lerp(chalk*.12,voidPlasmaColor(.30),plasmaWarmth)*coreHalo*(1.-shadow);
    bhCol+=voidPlasmaColor(.45)*einsteinGlow*(1.-shadow);
    bhCol+=partCol*pBack*1.12;
    // Event horizon swallows back disk, arches & background stars!
    bhCol=lerp(bhCol,float3(0,0,0),shadow);
    // Front equatorial accretion bridge & foreground orbital debris cross IN FRONT of shadow
    bhCol+=frontMask*diskCol*(.95-.08*collapse)*(1.-shadow*.82)*(1.-innerCore);
    bhCol+=partCol*pFront*1.20*(1.-shadow*.72)*(1.-innerCore);
    bhCol+=photonTint*photonRing*(.96+.28*plasmaWarmth);

    // === GRAVITATIONAL EYE SILHOUETTE (cosmic almond lensing shell + volumetric star-dust iris) ===
    // No biological white sclera or flat drawn lids; rare calm gravitational pulse instead of blinking.
    float gravPulse=pulseLife(0.92);
    float eyeW=lerp(1.06,.78,collapse*.86);
    float eyeH=lerp(.50,.33,collapse*.80)*(1.+.045*gravPulse);
    float pinch=collapse*.20;
    // Slight cosmic tilt linked smoothly to cursor tracking
    float2 ep=rotD;
    float exN=ep.x/max(eyeW,.25);
    float eax=abs(exN);
    // Almond envelope with elongated gravitational canthus tips pulling inward on click
    float almondEnv=pow(saturate(1.-eax*eax),.72+pinch);
    float upperY=-eyeH*almondEnv-.025*sin(exN*3.14159)*.35;
    float lowerY= eyeH*almondEnv-.025*sin(exN*3.14159)*.35;
    float lidDist=max(max(upperY-ep.y,ep.y-lowerY),eax-1.08);
    float inEye=ink(lidDist,.11);
    float rimBand=exp2(-26.*abs(lidDist))*smoothstep(1.14,.62,eax);
    // Dark-matter wisp strands wrapping the upper/lower almond arches & trailing off both corners
    // Use periodic orbital phase (period 32s, exact divisor of 7200s) for uptime invariance.
    float2 sOrb=float2(cos(spin*0.5),sin(spin*0.5));
    float archFlow=n2(float2(ep.x*3.6,ep.y*7.8+sin(ep.x*2.4)*1.2)+sOrb*.28);
    float archFlow2=n2(float2(ep.x*6.8,ep.y*12.5-archFlow*1.5)-sOrb*.36);
    float wispStrand=pow(saturate(.55*archFlow+.45*archFlow2),1.35);
    float outerFolds=exp2(-9.5*max(0.,lidDist+.02))*smoothstep(.0,.09,lidDist+.06)*wispStrand*smoothstep(1.38,.55,eax);
    float canthusFlare=exp2(-5.5*abs(ep.y))*exp2(-3.2*abs(eax-.98))*smoothstep(.50,1.02,eax)*(.42+.58*wispStrand);
    // Volumetric cosmic iris nested between horizon and almond shell (seamlessly fused with accretion disk!)
    // Use continuous integrated material3.w instead of multiplying spin (t) by collapse — uptime-invariant!
    float irisOuterR=lerp(.58,.40,collapse*.72);
    float irisRing=smoothstep(horizonR*1.04,horizonR*1.28,r0)*(1.-smoothstep(irisOuterR*.72,irisOuterR*1.22,r0))*inEye;
    float irisSpin=ang+log(max(r0,.09))*lerp(1.4,3.8,collapse)-spin*.68-material3.w*.85-collapse*.95;
    float2 irisOrb=float2(cos(irisSpin),sin(irisSpin));
    float irisN1=n2(irisOrb*3.0+float2(r0*5.6,1.9));
    float irisN2=n2(irisOrb*6.2+float2(r0*9.5,4.3)+sOrb*.45);
    float irisFibers=pow(saturate(sin(irisSpin*9.0+irisN1*2.8)*.5+.5),1.7)*(.42+.58*irisN2);
    float irisRing2=exp2(-28.*abs(r0-horizonR*1.52+.024*(irisN1-.5)))*(.45+.55*irisN2);
    float irisDensity=irisRing*(.16+.62*irisFibers+.46*irisRing2)*(1.-.36*shadow);
    // Subtle dark-matter nebula sclera filling the outer corners of the almond (NO white biological tissue!)
    float cornerMask=saturate(inEye*(1.-smoothstep(horizonR*1.5,irisOuterR*1.35,r0)))*(1.-shadow);
    float cornerSwirl=n2(float2(exN*4.2+log(max(r0,.12))*1.1,ep.y*5.4)+sOrb*.34);
    float3 dmTint=lerp(chalk*float3(.22,.26,.36),voidPlasmaColor(.20),plasmaWarmth*.55);
    float3 lensArcTint=lerp(lerp(chalk,float3(.82,.88,1.0),.42),voidPlasmaColor(.76),plasmaWarmth*.84);
    float3 irisTint=lerp(voidRestColor(.38+.52*irisFibers,chalk),voidPlasmaColor(.30+.60*irisFibers),plasmaWarmth*.82);
    // Smooth radial fade before rRaw=1.65 early-out eliminates any circular clipping arc!
    float shellFade=smoothstep(1.62,1.12,rRaw);
    // Integrate outer almond lensing arcs, corner dark-matter dust & volumetric cosmic iris
    bhCol+=dmTint*cornerMask*(.10+.22*cornerSwirl)*(.55+.45*plasmaWarmth)*shellFade;
    bhCol+=irisTint*irisDensity*(.54+.78*max(collapse,surge*.85))*(.58+.42*doppler)*shellFade;
    bhCol+=lensArcTint*(rimBand*(.42+.38*plasmaWarmth+.10*gravPulse)+outerFolds*(.28+.34*plasmaWarmth)+canthusFlare*(.40+.55*plasmaWarmth))*shellFade;
    // Soft luminous lensing sheen modulated by dark-matter wisps (feels curved & natural, not a vector line)
    float rimCore=exp2(-48.*abs(lidDist-.006))*smoothstep(1.06,.45,eax)*(.48+.52*wispStrand);
    bhCol+=lerp(float3(.80,.86,.98),voidPlasmaColor(.90),plasmaWarmth*.72)*rimCore*(.38+.42*plasmaWarmth)*shellFade;
    // Suppress background strictly outside far gravitational field to keep desktop calm
    float bhLuma=dot(bhCol,float3(.2126,.7152,.0722));
    bhCol=bhCol/(1.0+.46*max(0.0,bhLuma-.62));
    bhCol*=(1.+.12*color.w)*smoothstep(.006,.22,lid)*fadeSleep;
    float4 rm=float4(saturate(irisRing+ink(r0-outerDisk,.15))*(1.-shadow),
                     saturate(cornerMask+outerFolds),0.,
                     ink(abs(r0-horizonR*1.04)-.045,.03)*(1.-shadow));
    return float4(saturate(finishMaterial(bhCol,p,lensedD,px,rm,saturate(photonRing*.85+rimCore*.45))),1);
}
