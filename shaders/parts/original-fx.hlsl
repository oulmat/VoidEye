
// Approximate the eye's silhouette only for FX masks. Actual lid contours,
// iris and optics are always drawn by original(); this never makes geometry.
float2 originalFxMask(float2 p,float lid,float strain) {
    float x=p.x,y=p.y+.087*x-.012;
    float arch=saturate(1-x*x), hump=pow(arch,.78), cap=pow(saturate(1-.945*x*x),.70);
    float crease=.023+.18*arch;
    float upper=lerp(crease,-(.362+.023*strain)*hump*(1-.11*x),pow(lid,1.10));
    float lower=lerp(crease,.325*hump*(1-.18*x),smoothstep(.0,.84,lid));
    float aperture=ink(max(max(upper-y,y-lower),abs(x)-.99),.024)*smoothstep(.006,.035,lid);
    float crown=-.617*cap+.037*x, foot=.555*cap*(1-.19*x);
    float silhouette=ink(max(max(crown-y,y-foot),abs(x)-1.026),.053);
    return float2(silhouette,aperture);
}
// Radiation-camera salt/noise remains anchored to physical screen pixels.
// Time phases are per-cell and events expire in place, not outward particles.
float2 originalSalt(float2 sv,float pitch,float probability,float power) {
    float2 tile=floor(sv/pitch);
    float phase=h2(tile+float2(47.1,17.2));
    float moment=clock.x*23+phase;
    float tick=floor(moment);
    float key=tick-floor(tick/4096)*4096;
    float2 eventCell=tile+float2(19.73,7.17)*key;
    float id=h2(eventCell+float2(11.9,5.6));
    float strength=0;
    float mote=0;
    [branch] if(id<probability) {
        float life=lerp(.34,.96,h2(eventCell+107));
        if(frac(moment)<life) {
            strength=h2(eventCell+float2(28.7,93.1));
            float2 jitter=float2(h2(eventCell+51),h2(eventCell+73))-.5;
            float2 local=frac(sv/pitch)-.5+jitter*.46;
            float radius=lerp(.24,.53,h2(eventCell+29));
            // Mostly one white pixel, occasional tiny two-pixel flecks.
            local.y*=lerp(1,1.67,step(.91,strength));
            mote=step(dot(local,local),radius*radius)*(.53+.45*strength)*power;
        }
    }
    return float2(mote,strength);
}
// A short tracking-register burst, repeated only during the enabled stress
// envelope. Two fine rows expand outward from the eye for about 80 ms.
// This exact row mask also displaces the on-eye scan sample below.
float2 originalTrackBurst(float2 p,float pixel) {
    float cycle=clock.x*1.9+.38;
    float id=floor(cycle),phase=frac(cycle);
    float envelope=smoothstep(.0,.026,phase)*(1-smoothstep(.087,.157,phase));
    if(envelope<.001) return 0;
    float center=(h2(float2(id,71.8))-.5)*.51 + .012*phase;
    float mainLine=ink(abs(p.y-center)-pixel*1.18,pixel*.58);
    float echo=ink(abs(p.y-center-pixel*4.3)-pixel*.62,pixel*.49)*.53;
    float reach=.94+1.4*smoothstep(.025,.135,phase);
    float extent=ink(abs(p.x)-reach,.085)*exp2(-1.13*max(0,abs(p.x)-.76));
    return float2(saturate(mainLine+echo)*envelope*extent,id);
}
float3 originalStressFX(float2 sv,float2 q,float surface) {
    float stress=saturate(shape.w);
    float power=smoothstep(.12,.85,stress)*saturate(effects.z*1.8)*(1-saturate(clock.z));
    if(power<.003) return 0;
    float dim=max(2,min(screen.x,screen.y));
    float pitch=max(2.,floor(dim/1080.*2+.5));
    float2 p=q/.56;
    float r=length(p*float2(1,1.56));
    // Falloff is tied to the eye silhouette. The nonzero floor retains
    // scattered camera snow in distant corners; at the eye it is much denser.
    float near=exp2(-2.8*max(0,r-1.04));
    float probability=lerp(.0030,.0215,near)*power*saturate(surface);
    float2 salt=originalSalt(sv,pitch,probability,power*lerp(.74,1,near));
    float3 particleColor=lerp(float3(1,.71,.64),float3(1,.99,.97),step(.10,salt.y));

    // Outward envelopes modulate narrow horizontal VHS row fragments, not
    // the stationary particles. A second tracking band has short discontinuous
    // chunks, and falls away from the eye. No global coherent luminance pulse.
    float time=clock.x;
    float rowPitch=max(3.,floor(dim/1080.*4+.5));
    float row=floor(sv.y/rowPitch);
    float tick=floor(time*13), rowID=h2(float2(row,tick+7));
    float phase=frac(time*1.43);
    float ringR=.86+2.0*phase;
    float ripple=exp2(-15*abs(r-ringR));
    ripple=max(ripple,.64*exp2(-18*abs(r-(.86+2*frac(phase+.48)))));
    float trackR=.18+1.05*frac(time*1.08+.31);
    float tracking=exp2(-33*abs(abs(p.y)-trackR))*exp2(-1.6*max(0,abs(p.x)-.66));
    float fragment=0;
    float event=smoothstep(.06,.66,clock.y)*power;
    [branch] if(event>.003 && rowID>1-lerp(.021,.17,saturate(ripple+.82*tracking))) {
        float jump=(rowID-.5)*95*dim/1080.;
        float cell=floor((sv.x+jump)/max(24.,53*dim/1080.));
        float run=step(.49,h2(float2(cell,row+tick)));
        float segment=abs(frac((sv.x+jump)/max(24.,53*dim/1080.))-.5);
        float rowLine=ink(abs(frac(sv.y/rowPitch)-.5)-.12,.10);
        float torn=run*ink(segment-.40,.055);
        fragment=torn*rowLine*event*(.12+.32*ripple+.23*tracking)*lerp(.23,1,near);
    }
    // Rare thin fragments cross the sclera, but not a bright fill in a dark pupil.
    fragment*=lerp(.28,1,saturate(surface));
    // Stronger tracking peak: isolated red/grey paired scan lines, with
    // widening reach and broken horizontal chunks, never a bright slab.
    float3 burstColor=0;
    [branch] if(event>.04) {
        float px=1/max(2,.56*dim*eye.z);
        float2 burst=originalTrackBurst(p,px);
        if(burst.x>.002) {
            float col=floor(sv.x/max(20.,57*dim/1080.));
            float chip=h2(float2(col,burst.y+27));
            float cut=step(.17,chip);
            float hue=smoothstep(.49,1.33,abs(p.x));
            float3 redGrey=lerp(float3(1,.31,.16),float3(.78,.76,.72),hue);
            burstColor=redGrey*burst.x*event*cut*(.42+.18*chip)*lerp(.38,1,saturate(surface));
        }
    }
    return particleColor*salt.x+float3(1,.86,.81)*fragment+burstColor;
}
// Natural blink carries local, weaker tape interference only while the
// runtime pulse is present. A fully open calm eye never enters this effect.
float originalBlinkAmount(float lid) {
    float pulse=saturate(clock.y*effects.z*3.6);
    float closing=1-smoothstep(.47,.91,lid);
    return pulse*closing*(1-smoothstep(.10,.82,clock.z))*(1-.64*saturate(shape.w));
}
// One narrow tracking row follows the shutter closure, with a fainter echo.
// This same horizontal mask drives both the printed-row offset and light.
float originalBlinkBand(float2 p,float pixel,float lid) {
    float center=.203-.59*pow(lid,1.10)-.012;
    float mainLine=ink(abs(p.y-center)-pixel*1.32,pixel*.70);
    float echo=ink(abs(p.y-center-pixel*4.1)-pixel*.63,pixel*.54)*.46;
    float extent=ink(abs(p.x)-1.10,.075);
    return saturate(mainLine+echo)*extent;
}
float3 originalBlinkFX(float2 sv,float2 p,float2 q,float pixel,float lid,float3 visible) {
    float openPhase=smoothstep(.035,.16,lid)*(1-smoothstep(.42,.91,lid));
    float gate=openPhase*(1-smoothstep(.08,.82,clock.z));
    float peak=max(visible.r,max(visible.g,visible.b));
    float tissue=smoothstep(.025,.16,peak);
    float x=p.x,y=p.y+.087*x-.012,arch=saturate(1-x*x);
    float hump=pow(arch,.78), crease=.023+.18*arch;
    float upper=lerp(crease,-(.362+.023*shape.y)*hump*(1-.11*x),pow(lid,1.10));
    float fold=abs(y-upper);
    float local=exp2(-52*fold)*arch*gate*tissue;
    float3 edgeColor=lerp(saturate(color.rgb),float3(1,.76,.58),.68);
    float digital=originalBlinkAmount(lid);
    float scan=lerp(1,.46+.54*h2(floor(p*float2(94,71))),digital);
    float3 result=edgeColor*local*.12*scan;
    if(digital<.002) return result;

    // More noticeable than the former edge-only pin grain: stationary
    // white flecks on the visible shutter/sclera and just around its rim.
    // Never paint a dense white field inside the opening's dark pupil.
    float2 mask=originalFxMask(p,lid,shape.y);
    float rr=length(q/.56*float2(1,1.56));
    float rim=exp2(-5.4*max(0,rr-1.04))*ink(abs(p.x)-1.12,.055);
    float density=saturate(tissue*.95+.075*mask.y*(1-tissue)+.14*rim*(1-mask.x));
    float dim=min(screen.x,screen.y);
    float pitch=max(2.,floor(dim/1080.*2+.5));
    float spark=0;
    if(density>.002) spark=originalSalt(sv,pitch,(.015+.009*exp2(-14*fold))*digital*density,.82*sqrt(digital)).x;
    result+=float3(1,.98,.95)*spark;

    // Brief tracking streak with independently displaced printed chunks.
    // Restricted to the old eye scissor; no ambient/full-screen blink snow.
    float band=originalBlinkBand(q/.56,pixel,lid);
    if(band>.002) {
        float chunk=floor(sv.x/max(19.,48*dim/1080.));
        float id=h2(float2(chunk,floor(clock.x*14)+53));
        float broken=step(.16,id)*(.60+.40*id);
        float3 tint=lerp(float3(1,.34,.19),float3(.88,.82,.76),smoothstep(.42,.99,abs(p.x)));
        result+=tint*band*broken*digital*.62*lerp(.54,1,tissue);
    }
    return result;
}
