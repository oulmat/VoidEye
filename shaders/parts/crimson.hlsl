
// Crimson. Hellish organic eye: dark bruised veined tissue, scorched fissures,
// asymmetric fleshy torn lids, twisted muscular iris & radiation/VHS stress.
float4 crimson(float2 p,float px,float lid) {
    float flex=saturate(shape.y), life=idleLife(), stress=saturate(shape.w);
    float mg=saturate(flex+life+stress);
    float t=clock.x*step(.0001,mg);
    float throb=flex*pow(.5+.5*sin(t*2.6),4)+.45*pulseLife(1.2)+.55*stress*pow(.5+.5*sin(t*9.5),2);
    float x=p.x, ax=abs(x);
    float arch=pow(saturate(1-x*x),.68);
    // Asymmetric fleshy warp deforms organically in motion (no rigid comb!)
    float asymL=sin(x*5.3+.9+flex*.8*sin(t*.7))*.038+sin(x*13.7-t*.45*flex)*.014*(flex+.6*stress);
    float asymB=cos(x*4.7-.5-flex*.7*cos(t*.6))*.034+sin(x*11.3+t*.55*flex)*.012*(flex+.5*stress);
    float y=p.y+.068*ax-.052*x-.032;
    float a=max(px*1.3,.0012);
    float fullTop=-(.345+.042*throb)*arch+asymL*arch;
    float fullBot=(.378+.016*throb)*arch+asymB*arch;
    float crease=.052+.040*arch;
    float l=lerp(crease,fullTop,pow(lid,1.08));
    float b=lerp(crease,fullBot,smoothstep(.0,.86,lid));
    float cut=max(max(l-y,y-b),ax-.995);
    float fullCut=max(max(fullTop-y,y-fullBot),ax-.995);
    if(fullCut>.26 || ax>1.12) return float4(0,0,0,1);
    float2 w=float2(x*5.6,y*10.2)+flex*.16*float2(sin(t*.9),cos(t*.8));
    float wet=n2(w);
    float midN=n2(w*float2(2.7,3.1)+2.3*wet);
    float grain=n2(w*float2(6.4,3.8)+1.9*midN);
    float edge=cut+.034*(grain-.5)+.028*(wet-.5)+.014*(midN-.5);
    float fullEdge=fullCut+.034*(grain-.5)+.028*(wet-.5)+.014*(midN-.5);
    // Asymmetric torn fleshy folds (NO uniform comb spikes!)
    float tornFreq=n2(float2(x*9.5+sign(y)*3.1,2.4*midN+flex*.22));
    float foldThick=.058+.115*pow(saturate(tornFreq+.22*(grain-.4)),1.7)*arch;
    float tearNotch=smoothstep(.62,.92,n2(float2(x*23.0+3.7*sign(y),wet*2.2)))*.048*arch;
    float shell=ink(fullEdge-foldThick+tearNotch,a*2.2)*ink(ax-1.03,a*2.5);
    // Second recessed smoky flesh bruise halo
    float bruise=exp2(-11*max(0,fullEdge-.015))*ink(fullEdge-.21*arch,.045)*(.45+.55*midN)*arch;
    float3 blood=saturate(color.rgb);
    float3 darkFlesh=blood*float3(.22,.03,.035);
    float3 scorch=lerp(blood,float3(1.0,.52,.16),.62)*1.25;
    float3 hot=lerp(blood,float3(1.0,.82,.56),.76);
    // Scorched organic cracks running through the fleshy eyelid folds
    float crack=ink(abs(frac(x*7.2+y*9.4+2.1*wet)-.5)-.04,.07+px*8)*smoothstep(.35,.85,midN);
    float crackGlow=crack*(.18+.92*stress+.28*throb)*shell;
    float rimFold=exp2(-28*abs(edge-.024-.012*(midN-.5)))*arch;
    float creaseA=exp2(-40*abs(fullEdge-.092-.022*wet))*arch;
    float shut=1-smoothstep(.01,.26,lid);
    float lidTex=(.16+.38*wet+.28*grain)*(.58+.42*midN);
    float3 col=lerp(darkFlesh,blood*.78,lidTex)*shell;
    col*=1-.48*creaseA;
    col+=blood*bruise*.24+scorch*crackGlow*.55;
    col+=blood*shell*rimFold*.32+hot*shell*rimFold*(.14+.22*wet+.25*stress)*arch;
    // Closed seam across opaque torn fleshy lid plate
    col*=1-.62*shut*exp2(-44*abs(y-crease-.018*(wet-.5)));
    col+=scorch*shell*shut*exp2(-75*abs(y-crease+.007))*(.18+.35*stress);
    // Subtle dark cinder flecks clinging to outer torn skin
    float cinder=step(.91,h2(floor(p*float2(78,60))))*ink(fullEdge-.20*arch,.03)*(.5+.5*sin(t*3+grain*9));
    col+=scorch*.16*cinder*arch*(.4+.6*flex+.8*stress);
    float4 rm=float4(0,0,shell,0); float2 su=p; float specMask=0;
    float openMask=ink(edge,a*1.7)*smoothstep(.006,.035,lid);
    [branch] if(openMask>.001) {
        float2 travel=float2(.410,.156);
        float ir=.428+.016*throb+.018*stress;
        float2 d=lens(p,travel,ir);
        float r=length(d), theta=atan2(d.y,d.x+1e-7);
        r+=.018*life*sin(theta*5+t*1.12)+.014*stress*sin(theta*7-t*8);
        // Heterogeneous DARK bruised crimson sclera (no smooth flat pink!)
        float2 sUV=globeUV(p,travel*.54,1.);
        float2 gNorm=p*float2(.90,1.25);
        float nz=sqrt(saturate(1-dot(gNorm,gNorm)));
        float diffuse=saturate(dot(float3(gNorm,nz),float3(-.24,-.30,.92)));
        float side=sign(sUV.x);
        float2 sf=float2(abs(sUV.x),sUV.y+.07*side);
        float sCloud=n2(sf*float2(4.6,5.8)+side*1.9+flex*.15*float2(sin(t),cos(t)));
        float sTissue=n2(sf*float2(14,18)+2.4*sCloud);
        float curl=sin(9.0*sf.x+4.2*sCloud+4.6*sf.y+side+.28*throb);
        float vPath=(sf.y+.072*curl+.24*(sCloud-.5))*3.8+.14*grain;
        float vThick=ink(abs(frac(vPath)-.5)-.055,.070+px*4);
        float vFork=ink(abs(frac(vPath+.85*sCloud+.38*sin(8*sUV.x+sUV.y*5))-.5)-.036,.065+px*8)*smoothstep(.24,.76,sCloud);
        float vFine=0;
        [branch] if(clock.w>.62) {
            vFine=ink(abs(frac(vPath*2.9+.40*sin(sCloud*13+sf.x*9))-.5)-.024,.045+px*14)*smoothstep(.28,.82,sTissue);
        }
        // Scorched subsurface ember pocket glowing inside dark veins during stress/pulse
        float scorched=smoothstep(.58,.90,sTissue+.20*sCloud)*smoothstep(.15,.72,diffuse);
        float vCover=saturate(vThick*.88+vFork*.60+vFine*.36);
        float lidAO=smoothstep(.008,.20,-edge);
        float cornerShade=smoothstep(.60,.98,ax);
        float limbAO=exp2(-11*max(0,r-1));
        float3 bruisedBase=lerp(darkFlesh*.85,blood*.52,(.32+.46*sCloud)*(.72+.28*sTissue));
        float3 tissueLit=lerp(blood*.82,float3(.95,.54,.38),.40);
        float pocket=saturate(.22+.46*lidAO*(1-cornerShade)+.14*sCloud-.24*limbAO)*(1-.76*vCover)*(1-.14*stress);
        float3 field=lerp(bruisedBase,tissueLit,pocket)*(.48+.54*diffuse)*lerp(.38,1,lidAO);
        field=lerp(field,darkFlesh*.65,saturate(vThick*.68+vFork*.38));
        field+=scorch*(.12*scorched+.62*stress*vThick*(.5+.5*sin(t*14+sf.x*7)))*lidAO;
        float meniscus=exp2(-52*abs(y-b+.022))*smoothstep(.2,.8,1-ax)*lidAO;
        field+=hot*.18*meniscus;
        // Dense twisted organic muscular iris + pores/crypts + uneven rays
        float pupil=clamp(.19+.58*motion.z,.21,.72);
        float2 z=d; z.x*=1+.10*abs(d.y);
        float hole=pupilMask(z,pupil,.88,px);
        float span=slitSpan(z,pupil,.88,1.0);
        float u=theta*.15915494+.5;
        float rWarp=n2(float2(cos(theta),sin(theta))*2.3+float2(span*5.2,span*3.7)+wet);
        float twist=u*34+.95*sin(5*theta+3.2*span+throb)+.42*rWarp+.12*sin(11*span+theta*17)+life*.24*sin(8*span-t*1.1+theta*3);
        float bundle=wrapHash(floor(twist),34);
        float cable=groove(twist,.19,.08+px*10);
        float sinew=groove(twist*2.8+.58*sin(9*span+6*theta+wet),.11,.065+px*18);
        float pores=0;
        [branch] if(clock.w>.62) {
            float pN=n2(float2(cos(theta),sin(theta))*5.4+float2(span*11.0,-span*7.5)+rWarp*1.8);
            float crypt=ink(abs(frac(span*6.2+.48*sin(twist*1.3)+.62*wet)-.5)-.08,.075)*smoothstep(.10,.46,span)*(1-smoothstep(.76,.95,span));
            pores=.36*crypt*smoothstep(.28,.82,pN)+.22*smoothstep(.68,.92,pN)*smoothstep(.08,.75,span);
        }
        // Uneven jagged raised collarette following ACTUAL slit perimeter
        float collar=exp2(-26*abs(span-.20-.055*sin(theta*9+wet*2.4+throb)-.035*(rWarp-.5)));
        float unevenRay=wrapHash(floor(u*19+rWarp*.6),19);
        float raySpoke=ink(abs(frac(u*19+.22*sin(span*5+theta*4))-.5)-(.08+.12*unevenRay),.09)*smoothstep(.05,.35,span)*(1-smoothstep(.68,.98,span));
        float limbus=smoothstep(.76,.98,r);
        float heat=(.26+.72*bundle)*(1-.62*cable)+.30*sinew+.26*raySpoke-pores+.20*grain;
        float bowl=.74+.30*saturate(.52-d.x*1.6-d.y*1.4);
        float3 irisCol=lerp(darkFlesh,blood,saturate(heat))*bowl*(1-.82*limbus);
        irisCol+=scorch*collar*(.38+.36*bundle+.35*stress)*(.55+.45*color.w);
        irisCol+=scorch*exp2(-8*abs(span-.52))*saturate(.25+.55*heat)*(.22+.26*sinew)*(.35+color.w);
        // Ragged organic pupil border (no smooth geometric oval!)
        float ragged=hole;
        float rEdge=.032*(grain-.5)+.026*(rWarp-.5);
        float2 zAxes=lerp(pupil.xx,float2(.14*pupil+.027,.88),shape.x);
        float2 zq=z/max(zAxes,.001);
        float pd=length(zq)+.31*shape.x*abs(zq.y)-1+rEdge;
        ragged=ink(pd,.014+px*5);
        float innerRim=exp2(-24*abs(pd-.04))*saturate(1-ragged);
        irisCol+=scorch*(.32+.45*stress)*innerRim;
        irisCol*=(1-.995*ragged)*(.72+.34*wet);
        // Warm curved wet corneal reflection (separate glassUV)
        float2 gc=glassUV(p,travel,ir);
        float arc=exp2(-70*abs(length(gc*float2(1.22,1))-.78))*smoothstep(.14,.62,-gc.y)*smoothstep(-.35,.28,-gc.x);
        float gleam=exp2(-130*dot(gc+float2(.24,.38),gc+float2(.24,.38)));
        float inner=pupilSpark(pupilGlassUV(d,gc,float2(.088,.11)),ragged,.038,1.3,px)*(1-.68*gleam);
        float ghost=exp2(-220*dot(gc-float2(.22,-.26),gc-float2(.22,-.26)))*.28;
        float3 wetWhite=lerp(hot,float3(1.0,.96,.90),.62);
        irisCol+=wetWhite*(.72*arc+1.06*gleam+.92*inner+ghost);
        specMask=saturate(.72*arc+gleam+inner+ghost);
        float im=ink(r-.982+.048*(grain-.5)+.022*(midN-.5),a*2.6);
        float3 eyeCol=lerp(field,irisCol,im);
        eyeCol*=lerp(.40,1,smoothstep(.004,.16,y-l));
        rm=float4(im*(1-ragged)*openMask,openMask*(1-im),shell*(1-openMask),
                  im*ink(span-.10,.06)*(1-ragged)*openMask);
        su=lerp(sUV,d*ir,im);
        col=lerp(col,eyeCol,openMask);
    }
    return expose(finishMaterial(col*(1-effects.x*.30*(1-grain)),p,su,px,rm,specMask),lid);
}

// Crimson hellish fullscreen stress FX: non-translating radiation speckles (denser
// near eye) + short horizontal ember/VHS tear strips. Strictly gated by stress>0.10.
float3 crimsonStressFX(float2 sv,float2 q,float surface) {
    float g=saturate(effects.z);
    float level=smoothstep(.10,.95,shape.w)*g;
    if(level<.001) return 0;
    float d=length(float2(q.x/1.18,q.y/.78));
    float nearEye=exp2(-max(0,d-.72)*1.30);
    float pitch=max(1.8,2.0*min(screen.x,screen.y)/1080.);
    // Instantaneous asynchronous pixel pops (NO flying stars!)
    float2 cell=floor(sv/pitch);
    float phase=h2(cell+float2(31.7,59.3));
    float moment=clock.x*24.+phase;
    float tick=floor(moment);
    float key=tick-floor(tick/4096.)*4096.;
    float id=h2(cell+float2(17.13,11.71)*key+7.3);
    float prob=saturate(level*(.046*nearEye+.006)*surface);
    float life=frac(moment);
    float pop=step(1.-prob,id)*step(life,.48)*smoothstep(.0,.08,life)*(1-smoothstep(.26,.48,life));
    float isWhite=step(.42,h2(cell+key*3.7));
    float3 speckCol=lerp(float3(1.0,.42,.18),float3(.98,.95,.92),isWhite)*pop*(.55+.45*h2(cell+9.1));
    // Short irregular horizontal VHS tracking strips (non-periodic spans & starts)
    float row=floor(sv.y/max(2.0,2.8*min(screen.x,screen.y)/1080.));
    float rt=floor(clock.x*16.+h2(float2(row,3.1))*3.0);
    float rId=h2(float2(row,rt+19.3));
    float band=exp2(-11.*abs(abs(q.y)-(.18+.52*frac(clock.x*.85))));
    float xN=sv.x/max(1.0,screen.x);
    float segStart=frac(rId*17.3+h2(float2(row,rt+41.7))*0.86)-0.08;
    float segLen=.03+.18*pow(h2(float2(row+7.1,rt+11.9)),2.2);
    float inMain=step(segStart,xN)*step(xN,segStart+segLen);
    float segStart2=frac(segStart+.31+.38*h2(float2(row+13.7,rt+2.3)));
    float segLen2=.015+.09*pow(h2(float2(row+29.3,rt+7.9)),2.0);
    float inEcho=step(segStart2,xN)*step(xN,segStart2+segLen2)*step(.55,h2(float2(row,rt+53.1)));
    float tear=step(1.-level*(.036+.082*band),rId)*saturate(inMain+inEcho)*nearEye;
    float vhsWhite=step(.64,h2(float2(row+floor(xN*9.0),rt+5.1)));
    float3 vhs=lerp(float3(1.0,.16,.07),float3(.95,.88,.84),vhsWhite)*tear*.44;
    return max(speckCol,vhs);
}
