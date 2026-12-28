
float3 terminalCRT(float2 sv) {
    float2 uv=sv/screen.xy;
    float t=clock.x;
    float scan=.5+.5*cos(sv.y*2.0943951);
    float grain=clock.w>.52?h2(floor(sv/float2(7,3))):.5;
    float wave=.5+.5*sin(uv.y*13.8+t*.56+.07*sin(uv.x*9.));
    float sync=exp2(-190*abs(frac(uv.y-t*.042)-.52));
    float tear=step(.91,h2(float2(floor(sv.y/4),floor(t*5))));
    float vignette=.53+.47*saturate(1-dot(uv-.5,uv-.5)*1.5);
    float value=(.0045+.014*scan+.0042*grain+.003*wave+
                 sync*(.027+.016*clock.y)+.003*tear*clock.y+.005*step(.993,grain))*vignette;
    value*=saturate(effects.z*3+.56)*(1-saturate(clock.z));
    return min(.0469,value)*float3(.28,1,.48);
}

float4 PSMain(float4 sv:SV_Position):SV_Target {
    const float PI=3.14159265;
    float scale=max(2,min(screen.x,screen.y)*eye.z);
    float2 q=(sv.xy-eye.xy*screen.xy)/scale;
    int preset=(int)round(clamp(effects.w,0,5));
    bool crtOn=preset==2 && effects.z>.001 && clock.z<.85;
    bool stormOn=preset==0 && shape.w>.12 && effects.z>.001 && clock.z<.85 && eye.w>.08;
    bool crimsonOn=preset==1 && shape.w>.10 && effects.z>.001 && clock.z<.85 && eye.w>.08;
    bool corruptOn=preset==4 && effects.z>.001 && clock.z<.85 && eye.w>.06;
    bool hasCorruptP=preset==4 && particleMeta.z>3.5 && particleMeta.x>.5;
    bool corruptBurst=corruptOn && (shape.w>.04 || clock.y>.10 || hasCorruptP);
    float corruptBurstFade=corruptBurst ? smoothstep(.04,.14,max(shape.w,max(clock.y,particleMeta.y))) : 0.;
    float corruptOutPower=corruptBurst ? saturate(effects.z)*saturate(max(shape.w*1.12,max(clock.y*1.25,particleMeta.y)))*lerp(.35,1.,corruptBurstFade)
                                       : (corruptOn ? saturate(effects.z)*saturate(.28+clock.y*1.1+shape.w) : 0.);
    bool termEjectOn=(particleMeta.z==2. && particleMeta.x>.5) ||
                     ((shape.w>.015 || material3.w>.015) && eye.w>.08);
    // Void's local tide extends beyond the normal eye box during a click.
    if(preset==3) {
        if(clock.z>=.995 || eye.w<.006) return float4(0,0,0,1);
        return voidPlate(q/.56,1/(.56*scale),saturate(eye.w));
    }
    // Abyss: calm eye stays inside normal scissor; active portal/fall/impact renders fullscreen
    // without VHS artifacts or edge clipping.
    if(preset==5) {
        if(clock.z>=.995 || eye.w<=.006) return float4(0,0,0,1);
        bool abyssActive=shape.w>.008 || shape.x>.008 || abs(clock.y)>.008;
        if(!abyssActive && (abs(q.x)>.66 || abs(q.y)>.44)) return float4(0,0,0,1);
        return abyss(q/.56,1/(.56*scale),saturate(eye.w));
    }
    float3 ejected=0.;
    [branch] if(crtOn && termEjectOn) ejected=terminalEjectFX(sv.xy,q);
    bool inNormal=abs(q.x)<=.66 && abs(q.y)<=.44;
    bool inCorruptEye=corruptOn && abs(q.x)<=.69 && abs(q.y)<=.46;
    [branch] if (!inNormal && !inCorruptEye) {
        if(crtOn) {
            float3 bg=terminalCRT(sv.xy);
            bg=max(bg,ejected);
            return float4(bg,1);
        }
        if(stormOn) return float4(originalStressFX(sv.xy,q,1),1);
        if(crimsonOn) return float4(crimsonStressFX(sv.xy,q,1),1);
        if(corruptBurst || (corruptOn && abs(q.x)<=.96 && abs(q.y)<=.68)) {
            return float4(corruptedOutFX(sv.xy,q,saturate(eye.w),corruptOutPower,!corruptBurst),1);
        }
        return float4(0,0,0,1);
    }
    float2 p=q/.56;
    float quality=saturate(clock.w), time=clock.x;
    float pixel=1/(.56*scale);
    float gPower=saturate(clock.y*effects.z)*(preset==4?1.6:1);
    if(gPower>.002 && preset!=3 && preset!=5) {
        float tear=h2(float2(floor(p.y*26),floor(time*13)));
        float slice=h2(float2(floor(p.y*79),floor(time*19)+2.73));
        float jump=step(.79,tear)*(tear-.872)*6+step(.91,slice)*(slice-.95)*10;
        p.x-=.105*gPower*jump*saturate((1.14-abs(p.x))*7);
        float chip=h2(float2(floor(p.y*11),floor(time*8)+23));
        p.x+=.057*gPower*shape.w*step(.79,chip)*(chip-.89)*9*saturate((1.14-abs(p.x))*7);
    }
    float lid=saturate(eye.w);
    // Original-only VHS rip (UNCHANGED)
    if(preset==0 && effects.z>.001 && clock.z<.85 && lid>.035 && gPower>.002) {
        float crossing=smoothstep(.045,.15,lid)*(1-smoothstep(.48,.83,lid));
        float event=saturate(gPower*1.65)*max(.78*shape.w,crossing);
        float row=floor(p.y*61), id=h2(float2(row,floor(time*16)+41));
        float phase=frac(time*1.43);
        float band=exp2(-23*abs(abs(p.y)-(.11+.60*phase)));
        float rip=step(1-.10-.25*band,id)*(id-.85)*.65;
        p.x+=rip*event*saturate((1.12-abs(p.x))*7);
        if(stormOn) {
            float2 burst=originalTrackBurst(q/.56,pixel);
            float direction=2*step(.5,h2(float2(burst.y,41.3)))-1;
            p.x+=direction*.092*burst.x*event*saturate((1.14-abs(p.x))*7);
        }
    }
    // Original-only blink tear (UNCHANGED)
    if(preset==0 && lid<.91 && clock.z<.85) {
        float blinkDigital=originalBlinkAmount(lid);
        if(blinkDigital>.002) {
            float band=originalBlinkBand(q/.56,pixel,lid);
            float row=floor(p.y*59), id=h2(float2(row,floor(time*14)+89));
            float trail=exp2(-13*abs(p.y-(.203-.59*pow(lid,1.10)-.012)));
            float jump=step(1-.26*trail,id)*(id-.73)*.055;
            float direction=2*step(.5,h2(float2(floor(time*7),91.2)))-1;
            p.x+=blinkDigital*(direction*.096*band+jump)*saturate((1.14-abs(p.x))*7);
        }
    }
    // Crimson short horizontal VHS slice displacement during active stress
    if(crimsonOn && lid>.035) {
        float cRow=floor(p.y*52.), cId=h2(float2(cRow,floor(time*15.)+17.));
        float cRip=step(.82,cId)*(cId-.82)*2.6*shape.w*effects.z;
        p.x+=cRip*(step(.5,h2(float2(cRow,3.1)))*2-1)*.24*saturate((1.12-abs(p.x))*6);
    }

    float4 frame=float4(0,0,0,1);
    if(clock.z>=.995) return float4(0,0,0,1);
    {
        [branch] if(preset==0) frame=original(p,pixel,lid,saturate(shape.y),quality);
        else if(preset==1) frame=crimson(p,pixel,lid);
        else if(preset==2) frame=terminal(p,pixel,lid,false,0.,0.);
        else if(preset==4) frame=corrupted(p,pixel,lid);
    }
    if(stormOn) {
        float2 mask=originalFxMask(p,lid,shape.y);
        float visible=smoothstep(.02,.15,max(frame.r,max(frame.g,frame.b)));
        float density=lerp(1,saturate(visible*.95+.075*mask.y*(1-visible)),mask.x);
        frame.rgb=max(frame.rgb,originalStressFX(sv.xy,q,density));
    }
    if(crimsonOn) {
        float vis=smoothstep(.02,.14,max(frame.r,max(frame.g,frame.b)));
        float dens=lerp(1,saturate(vis*.92+.06),ink(length(float2(p.x,p.y*1.4))-.95,.15));
        frame.rgb=max(frame.rgb,crimsonStressFX(sv.xy,q,dens));
    }
    if(corruptOn) {
        float vis=smoothstep(.03,.16,max(frame.r,max(frame.g,frame.b)));
        frame.rgb=max(frame.rgb,corruptedOutFX(sv.xy,q,lid,corruptOutPower,!corruptBurst)*(1-vis*.82));
    }
    if(preset==0 && lid<.91 && clock.z<.85) {
        frame.rgb=saturate(frame.rgb+originalBlinkFX(sv.xy,p,q,pixel,lid,frame.rgb));
    }
    if(crtOn) {
        float x=abs(p.x);
        float arch=.385*pow(saturate(1-(x/.972)*(x/.972)),.66);
        float outside=smoothstep(.02,.07,max(abs(p.y)-arch*lid,x-.963));
        float3 crtBg=terminalCRT(sv.xy)*outside;
        if(termEjectOn) {
            bool hasTermB2=particleMeta.z>1.5 && particleMeta.z<2.5 && particleMeta.x>.5;
            float ejectMask=hasTermB2 ? 1. : smoothstep(-.05,.04,max(abs(p.y)-arch*lid,x-.963));
            crtBg=max(crtBg,ejected*ejectMask);
        }
        frame.rgb=max(frame.rgb,crtBg);
    }
    return frame;
}
