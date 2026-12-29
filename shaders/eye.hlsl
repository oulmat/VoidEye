// VoidEye | single-pass, texture-free D3D11 pixel engraving.
// The seven float4 slots are the public Rust ABI; no external includes at runtime.
#ifndef ART_DIRECTION
#define ART_DIRECTION 0   // 0: live engraving, 1: relief, 2: type blocks
#endif
cbuffer Frame : register(b0) {
    float4 screen; float4 eye; float4 frameMotion; float4 frameClock;
    float4 color; float4 effects; float4 frameShape;
};
// Per-invocation working values let Terminal replay the same optical helpers
// at detachment time. All other paths use the original b0 values.
static float4 motion=frameMotion, clock=frameClock, shape=frameShape;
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
float lookGlyph(float2 f,float tone,float aa,float seed) {
    // Density-ordered 3x5 glyphs: . : - + = * # @. Never sample a global atlas.
    uint n=(uint)min(7,floor(saturate(tone)*8));
    uint denseGlyph=seed<.35?29679u:(seed<.68?31599u:24445u);
    uint glyph=n==0?8192u:(n==1?1040u:(n==2?448u:(n==3?1488u:(n==4?3640u:(n==5?21973u:(n==6?24445u:denseGlyph))))));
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
    if(mode==1) return lerp(.28,lookGlyph(f,strength,aa,h),1-smoothstep(.085,.29,aa));
    if(mode==2) {
        float2 k=clamp((f-.075)/.85,0,.99999)*float2(2,4);
        uint2 ij=(uint2)floor(k);
        uint rank=(ij.y*5u+ij.x*3u)%8u;
        float on=smoothstep(float(rank)/8-.07,float(rank)/8+.08,strength);
        float dotR=lerp(.16,.42,stroke);
        float mark=lookRamp(length(frac(k)-.5)-dotR,max(.03,aa*3.1));
        float cellMargin=lookRamp(max(abs(f.x-.5),abs(f.y-.5))-.445,aa*.55);
        return lerp(strength*.53,on*mark*cellMargin,1-smoothstep(.11,.29,aa));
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

float4 VSMain(uint id: SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2,-2) + float2(-1,1), 0, 1);
}
// Optional GPU constant buffer b2 carrying detached eye fragments
// for Terminal (exact ASCII eye cells) and Corrupted (source-coupled eye tiles).
// Bound only for built-in classic shader; unbound/zeroed reads harmlessly as 0.
cbuffer ParticleBuffer : register(b2) {
    float4 particleMeta;   // x=active count, y=envelope, z=preset tag (2=Term,4=Corrupt), w=pitch
    float4 particleBounds; // min_x, min_y, max_x, max_y in eye p-space (q / 0.56)
    float4 particleSlots[1408]; // pos.xy, origin.xy; Terminal: pitch, lag, glitch, age
    float4 particleBirth[1408]; // gaze.xy, pupil, time; slit, flex, stress, openness
    uint4 tileHeads[512];       // 64 x 32, flying in low bits, peeling in high bits
    uint4 tileLinks[704];
};
// All geometry is in isotropic coordinates. D3D's viewport origin is top left.
float h2(float2 p) {
    float3 a = frac(float3(p.xyx)*float3(.1031,.1030,.0973));
    a += dot(a,a.yzx+33.33);
    return frac((a.x+a.y)*a.z);
}
float n2(float2 p) {
    float2 i=floor(p), f=frac(p); f=f*f*(3-2*f);
    return lerp(lerp(h2(i),h2(i+float2(1,0)),f.x),
                lerp(h2(i+float2(0,1)),h2(i+1),f.x),f.y);
}
float ink(float dist,float edge) { return 1-smoothstep(-edge,edge,dist); }
float hashAngle(float k) { return h2(float2(k,11.73)); }
// A 3x5 set of hand-drawn bitmask glyphs: colon, slash, plus, E, zero, dot.
// No texture, font atlas or Unicode shaping; antialiased cells disappear at small viewport sizes.
float typeInk(float2 p, float pitch, float px, bool binary) {
    float2 g=p/float2(pitch,pitch*1.50);
    float2 tile=floor(g), uv=frac(g);
    uint glyph=(uint)(h2(tile)*5.999);
    uint bitfield=glyph==0?1040u:(glyph==1?4681u:(glyph==2?1488u:(glyph==3?29647u:(glyph==4?31599u:1024u))));
    // Stable random 0/1 per detached cell, using the same 3x5 grid.
    if(binary) bitfield=glyph<3u?31599u:29850u;
    float2 m=uv*float2(4,6);
    uint2 c=(uint2)floor(m); float2 f=abs(frac(m)-.5);
    float pixelInk=(c.x<3&&c.y<5)?float((bitfield>>(c.y*3+c.x))&1u):0;
    return pixelInk*(1-smoothstep(.35,.52,max(f.x,f.y)))*saturate(pitch/max(px,.0001)*.5);
}
float typeInk(float2 p,float pitch,float px) {
    return typeInk(p,pitch,px,false);
}
// Original. Coordinates in half widths. The print stays on the screen while
// the iris, the two pockets of flame and the upper plate move behind it.
float nick(float sector, float r, float salt, float aa, float count) {
    float k=floor(sector), u=frac(sector)-.5;
    k-=count*floor(k/count);
    float w=hashAngle(k+salt), reach=hashAngle(k+salt+41);
    float h=smoothstep(.49+.36*reach,.96,r);
    float d=abs(u+.085*sin(17*r+8*w))-(.11+.30*w)*sqrt(h);
    return ink(d,aa)*smoothstep(.0,.17,h);
}
float4 original(float2 p, float px, float lid, float strain, float quality) {
    float density=saturate(effects.y), wear=saturate(effects.x);
    float slit=saturate(shape.x), stress=saturate(shape.w);
    float shake=stress*stress;
    float2 gaze=clamp(motion.xy,-1,1);
    float pulse=pulseLife(.72);
    float beat=strain*sin(clock.x*1.35)+.82*pulse;
    float2 drift=strain*float2(sin(clock.x*.83),cos(clock.x*.57))+
                 idleLife()*.38*float2(sin(clock.x*.53),cos(clock.x*.82));
    float pitch=.0176-.0061*density;
    float2 stepSize=pitch*float2(.67,1);
    float2 grid=p/stepSize;
    float2 cell=floor(grid);
    float resolved=smoothstep(1.6,4.0,pitch/px);
    float2 xy=lerp(p,(cell+.5)*stepSize,.53*resolved);
    float x=xy.x, y=xy.y+.087*x-.012;
    float ax=abs(x), arch=saturate(1-x*x);
    float a=max(.002,px*1.15);
    float hump=pow(arch,.78);
    float crease=.023+.18*arch;
    // Blink closes the aperture, not the skin silhouette. The upper plate
    // unfolds over the globe while the lower lip moves only a little.
    float sweep=1.;
    float lower=lerp(crease,.325*hump*(1-.18*x),smoothstep(.0,.84,lid));
    float upper=lerp(crease,-(.362+.023*strain)*hump*(1-.11*x),pow(lid,1.10));
    float cap=pow(saturate(1-x*x*.945),.70);
    float crown=lerp(crease,-.617*cap+.037*x,sweep);
    float foot=lerp(crease,.555*cap*(1-.19*x),sweep);
    // Offset two lid muscles. Corners keep their purchase during contraction.
    float fold=arch*(.015*sin(7*x+1.5*beat)+.009*sin(18*x+drift.x));
    upper+=lid*fold; lower+=lid*(.012*arch-.56*fold);
    crown+=sweep*(fold+.029*sin(5*x+drift.y)*cap);
    foot+=sweep*fold;
#if ART_DIRECTION == 1
    // High relief: swept, hooked corners and a narrow, slanted gaze.
    upper+=lid*(.068*arch+.09*x);
    lower-=lid*.044*arch;
    crown+=lid*(.06*arch+.085*x);
#elif ART_DIRECTION == 2
    // A wide staring socket with a broken, overprinted lower plate.
    upper-=.092*hump*lid;
    lower+=.045*hump*lid;
    crown-=.045*cap*lid;
    foot+=.054*cap*lid;
#endif
    if(ax>1.145 || y<crown-.155 || y>foot+.155) return float4(0,0,0,1);
    float tooth=h2(cell+17.5);
    float row=h2(float2(cell.y,93.1));
    float cloud=n2(xy*float2(6.7,8.3)+drift*.21+13);
    float chisel=n2(float2(31*x+7*y,13*y)+drift*.29+5);
    float patina=chisel;
    [branch] if(quality>.58) patina=n2(xy*float2(79,48)+.22*drift+24);
    float rag=(chisel-.5)*.041+(row-.5)*.019+(tooth-.5)*.034*wear*resolved;
    float rim=(cloud-.52)*.116+(patina-.48)*.061+rag*1.6;
    float cut=max(max(upper-y,y-lower)+rag*.61,ax-.99);
    float open=ink(cut,a)*smoothstep(.006,.035,lid);
    float brow=upper-lid*(.078-.043*x)*cap;
    float furrow=lower+lid*(.017+.026*x)*cap;
    float crest=max(crown-y,y-brow);
    float base=max(furrow-y,y-foot);
    float bottomLip=smoothstep(-.045,.069,y-furrow);
    float edge=max(min(crest,base),ax-1.026);
    float shell=ink(edge+rim*lerp(1,.53,step(0,y)),a+.005);
    float dry=smoothstep(.43,.88,.52*cloud+.32*chisel+.16*patina+ax*.24);
    float trim=smoothstep(-.095,.055,edge);
    float flakes=ink(edge+rim*.39-.052,a)*trim*step(.77,patina*.36+chisel*.32+tooth*.32);
    shell=saturate(shell+flakes*wear*resolved);
    [branch] if(open+shell<.001) {
        // Only a few tiny incandescent fragments, bounded by the same scissor.
        // Cell identity is stable, stress increases their number and travel.
        float rimGap=min(abs(y-crown),abs(y-foot));
        float scatter=(.26*stress+.08*idleLife())*exp2(-22*rimGap);
        float fleck=step(1-scatter,tooth)*ink(length(frac(grid)-.5)-(.11+.13*stress),.075);
        fleck*=ink(ax-1.11,.025)*(.5+.5*sin(clock.x*(2+3*tooth)+23*tooth));
        return float4(color.rgb*fleck*(.30+.55*stress)*smoothstep(.15,.55,lid),1);
    }
    // Anger is a separate grade driven by the existing continuous click envelope.
    // Preserve the user's tint at rest and warm optical highlights at peak stress.
    float anger=smoothstep(.22,.93,stress);
    float3 pigment=lerp(saturate(color.rgb),float3(1,.026,.008),anger*.92);
    float warm=saturate((pigment.r-max(pigment.g,pigment.b))*2);
    float3 red=pigment*lerp(1,float3(1.10,.88,.53),warm);
    float3 gold=lerp(pigment+.46*max(pigment.r,max(pigment.g,pigment.b)),
                     float3(1.37,.96,.54)*pigment.r,warm);
    float3 reflectionGold=gold;
    gold=lerp(gold,float3(1.37,.28,.085),anger*.59);
    red*=1+.15*anger;
    // Cuts across the upper lip straighten into horizontal scratches below.
    float fault=min(abs(x+.53+.40*y),abs(x-.46+.56*y))+.048*(chisel-.5);
    float split=abs(frac(24*x-9*y+cloud*2.7+.19*chisel)-.5);
    float gouge=ink(split-.11,.06)*smoothstep(.22,.7,patina)*step(y,brow);
    float body=saturate(.99+.24*chisel-.34*trim-.43*ax-.20*dry);
    float depth=saturate(min(abs(y-crown),abs(y-foot))*6.8);
    float fracture=abs(frac(9*x+2.7*y+.52*cloud+.05*chisel)-.5);
    float peel=ink(fracture-.064,.046)*smoothstep(.42,.82,patina)*trim;
    body*=1-.78*ink(fault-.008,.014)*trim;
    gouge*=.26+.92*exp2(-11*abs(fault));
    body*= (.52+.44*depth)*(1-.69*gouge)*(1-.75*peel);
    body*=1-.78*smoothstep(.45,.86,trim*.49+dry*.24+tooth*.32);
    // A compact stripe under the globe dissolves into dry flakes at its foot.
    float stripe=step(furrow,y)*ink(y-foot+.055+.042*x,.087)*cap;
    body=lerp(body,.85+.14*patina-.35*ax,stripe*.88);
    body*=1-.56*bottomLip*smoothstep(-.092,.037,y-foot);
    float cover=sweep*(1-smoothstep(.45,1,lid))*step(y,brow);
    body=lerp(body,.96-.38*ax+.07*patina,cover*.78);
    // The top plate folds along the moving lid, rather than fading or
    // flattening as one rigid painted shape. Creases are anchored to its skin.
    float blinkActivity=(1-smoothstep(.78,1,lid))*smoothstep(.025,.28,lid);
    float skinDist=max(0,brow-y)*(1+.81*(1-lid));
    float creaseA=exp2(-75*abs(skinDist-(.105+.030*sin(5*x+drift.x))*cap));
    float creaseB=exp2(-59*abs(skinDist-(.209+.042*sin(7*x+.7))*cap));
    float foldInk=(.28*creaseA+.17*creaseB)*(1-smoothstep(.45,1,lid))*cover;
    body*=1-foldInk;
    float3 col=lerp(red,lerp(red,gold,.29),cover*arch)*body*shell;
    col+=gold*cover*shell*.19*exp2(-7*abs(y+.21)-3*abs(x+.20));
    // A quick, thin tear-film rim follows the lid down/up, plus an occasional
    // local etched fleck. Never brightens the entire plate or monitor.
    float rimWet=exp2(-87*abs(y-brow+.009*cap));
    float blinkGrain=step(.93,tooth)*ink(length(frac(grid)-.5)-.17,.08);
    col+=reflectionGold*shell*blinkActivity*arch*(rimWet*(.16+.21*chisel)+.09*blinkGrain*exp2(-32*skinDist));
    float dew=exp2(-98*abs(y-furrow-.023)-24*abs(x+.73));
    col+=reflectionGold*shell*dew*color.w*lid;
    float lipLight=exp2(-26*abs(y-furrow-.056))*step(furrow,y);
    col+=shell*lipLight*red*(.18+.16*chisel)*arch;
    col=lerp(col,red*.76, stripe*lid*ink((furrow-y)+rag*.42,.009)*.68);
    // Closure seam stays engraved in the filled plate instead of exposing
    // a line of pupil or fading to a black flash.
    float shut=1-smoothstep(.01,.24,lid);
    col*=1-.48*shut*exp2(-53*abs(y-crease));
    float halo=0,reflection=0;
    float2 surfaceUV=p;
    float4 surfaceMasks=float4(0,0,shell,0);
    [branch] if(open>.001) {
        float radius=.478+.012*beat+.019*slit+.035*stress;
        // Optical contours sample a smoother subpixel coordinate underneath
        // the stationary print grid; the raster still sits above the lens.
        float2 opticXY=lerp(xy,p,.90);
        float2 ip=globeUV(opticXY-float2(.018,-.025),float2(.459,.234),radius)*radius;
        surfaceUV=ip;
        // Keep the pupil axis intact during impact. PSMain already supplies
        // short tracking tears to the whole plate, including the aperture.
        ip.x+=.005*shake*(1-saturate(slit))*sin(ip.y*17+clock.x*39);
        float r=length(ip)/radius;
        float angle=atan2(ip.y,ip.x+1e-8);
        float u=angle*.15915494+.5;
        r+=.009*strain*sin(angle*7+clock.x*1.41)+shake*.022*cos(angle*4-clock.x*12)
           +.018*idleLife()*sin(angle*5+clock.x*.91)*sin(clock.x*.72);
        // Independent corneal reflection can extend across the limbus as the
        // globe rolls. Visibility is limited by the actual open lid, not iris.
        float2 glass=glassUV(opticXY-float2(.018,-.025),float2(.459,.234),radius);
        // Bent panes of a light source reflected on a convex cornea.
        float glassR2=min(2.4,dot(glass,glass));
        float2 bent=glass*(1+.085*glassR2);
        float2 gl=bent+float2(lerp(.49,.28,slit),.373);
        gl.x+=gl.y*.16+.32*gl.y*gl.y;
        gl.y+=.21*gl.x*gl.x;
        float box=max(abs(gl.x)-.178,abs(gl.y)-.126);
        float mullion=min(abs(gl.x+.014-1.10*gl.y*gl.y),abs(gl.y-.008+.62*gl.x*gl.x));
        float pane=.72+.25*step(0,-gl.y)-.54*step(.0,gl.x)*step(.0,gl.y);
        float spec=saturate(color.w*1.95);
        float paneLip=exp2(-93*abs(box));
        float glint=ink(box,.014)*(.36+.64*smoothstep(.003,.018,mullion))*
                    saturate(pane+.48*paneLip)*spec;
        float flare=exp2(-19*max(0,box))*spec;
        float2 crescent=glass+float2(.21,.045);
        float glassArc=exp2(-93*abs(length(crescent)-.643))*
                       smoothstep(.16,.53,-crescent.y)*smoothstep(.0,.32,-crescent.x);
        float opticalVeil=(.27*glassArc+.13*paneLip)*spec*(1-.63*slit);
        // Globe/sclera is a slower, co-rotating surface behind stationary lids.
        // Screen-space print remains fixed. Actual vessel topology travels
        // approximately half the iris travel, with independent perspective.
        float2 scleraUV=globeUV(opticXY,float2(.263,.126),1.);
        float2 sf=float2(scleraUV.x,scleraUV.y+.087*scleraUV.x-.012);
        float3 field=0;
        [branch] if(r>.94) {
            // Two roots on the globe. Each junction inherits its parent's
            // displacement and tapers into the diffuse amber layer.
            float side=sign(sf.x);
            float2 f=float2(abs(sf.x),sf.y*side);
            float tide=n2(f*float2(7,11)+side*2);
            float run=.96-f.x;
            float v=f.y+.05+.07*side+.036*(tide-.5)+.043*sin(9*run+side)
                    +.011*sin(31*run+side*2);
            float fork1=max(0,run-.18-.037*side);
            float fork2=max(0,run-.37);
            float stem=abs(v+.07*run-.38*fork1);
            float branchA=abs(v+.07*run+.53*fork1-.49*fork2);
            float branchB=abs(v+.07*run-.38*fork1+.83*fork2+.009*sin(45*fork2));
            float spur=abs(v-.29+.19*run+.041*sin(13*run));
            float width=clamp(.024-.036*run,.004,.025);
            float vein=min(stem-width,branchA-width*.66);
            float faint=min(branchB-.006,spur-.009);
            // Sclera is a diffuse warm, pale volume before any vessel color.
            // Shade with the *aperture* distance and globe normal, not with a
            // side-dependent heat threshold which used to erase the whole wedge.
            float2 globeN=xy*float2(.84,1.05);
            float nz=sqrt(saturate(1-dot(globeN,globeN)));
            float diffuse=saturate(dot(float3(globeN,nz),float3(-.26,-.32,.91)));
            float lidLight=smoothstep(.003,.061+.158*arch,y-upper)*smoothstep(.0,.12,lower-y);
            float cornerShade=smoothstep(.80,1.,ax);
            float limbalShadow=exp2(-14*max(0,r-1));
            float artery=ink(vein,.005+2*px);
            float vesselHalo=exp2(-37*abs(vein));
            float capillary=ink(faint,.012+px)*saturate(.45+tide)*smoothstep(.0,.28,run);
            float marrow=abs(vein)*4;
            // The broad exposed pocket stays light-even at extreme gaze. The
            // red veins can darken their own channels, not the surrounding tissue.
            float broadLight=lidLight*(1-smoothstep(.72,.982,ax));
            float pale=saturate(.36+.51*broadLight+.13*tide-.12*limbalShadow);
            float veinCover=saturate(.85*artery+.27*vesselHalo+.61*capillary);
            pale*=1-.76*veinCover;
            pale*=1-.15*anger;
            float peak=max(.09,max(pigment.r,max(pigment.g,pigment.b)));
            float3 ivory=lerp(lerp(pigment/peak,float3(1,1,1),.70)*1.23,float3(1.40,1.00,.60),warm);
            ivory=lerp(ivory,float3(1.38,.82,.46),anger*.34);
            float glossPocket=.72+.28*diffuse;
            float volume=(.57+.43*lidLight)*glossPocket*(1-.09*cornerShade);
            field=lerp(red*(.62+.25*tide),ivory,pale)*volume;
            field=lerp(field,red*(.46+.24*tide),saturate(.53*artery+.13*vesselHalo));
            field*=1-.13*artery-.08*capillary;
            field+=ivory*.11*color.w*exp2(-22*abs(marrow-.17))*lidLight*(.42+.58*diffuse);
            // Preserve a soft incandescent boundary if the iris swells in anger.
            field+=gold*.11*slit*exp2(-13*abs(r-1.035))*lidLight;
            halo=pale*lidLight;
#if ART_DIRECTION == 1
            float heat=pale;
            field*=.29+.71*smoothstep(.06,.43,abs(frac(5*heat+.4*chisel)-.5));
#elif ART_DIRECTION == 2
            field*=.52+.58*step(.39,patina);
#endif
        }
        float3 disc=0;
        [branch] if(r<1.06) {
            // Stationary limbus, opposite pulls at the inner folds. All etched
            // features share the same turn; never feed plate noise into the cut.
            float pr=clamp(motion.z*1.29,.109,.81);
            float heat=max(slit,anger);
            float pull=saturate((1-r)/max(.21,1-pr));
            float driftAngle=(.006*beat+.004*idleLife()*sin(clock.x*1.17)*sin(2*angle+.9))*pull;
            float piston=sin(7*angle+1.6*beat);
            float turn=u+driftAngle+.006*sin(5*angle+.9)+.004*sin(11*angle+3*r)
                      +pull*(.004*strain*piston+shake*.005*sin(8*angle+5*r-clock.x*9)
                             +.014*heat*sin(clock.x*4.8+angle*5.));
            float2 axes=float2(lerp(pr,.083+.014*pr,slit),lerp(pr,.559+.061*pr,slit));
            float2 d=ip/radius;
            d.x+=slit*(.055*d.y*d.y-.014*d.y);
            float2 heading=normalize(d+float2(1e-7,0));
            float2 rayToHole=heading/axes;
            // Collarette begins at the actual elliptical/slit pupil perimeter,
            // not at the circle radius after the pupil has already narrowed.
            float pupilBoundary=1/max(.1,length(rayToHole)+.53*slit*abs(rayToHole.y));
            float2 pupil=d/axes;
            float pupilDist=length(pupil)+slit*.53*abs(pupil.y);
            // Expressive iris-local organic ragged pupil contour (round & vertical slit).
            float basePhase=turn*19+.23*sin(5*angle+4*saturate((r-pupilBoundary)/max(.21,1-pupilBoundary)));
            float bk=floor(basePhase);
            float bId=bk-19*floor(bk/19);
            float bKey=hashAngle(bId+.63);
            float irisN1=n2(d*14.5+float2(3.7,8.2));
            float irisN2=n2(d*34.0+float2(11.4,2.9));
            float roundJag=.088*(bKey-.46)+.082*(irisN1-.5)+.056*(irisN2-.5)*(.65+.35*density)
                          +.034*sin(angle*7.+1.1)*cos(angle*11.-.5);
            float tipTaper=1.-.42*smoothstep(.58,.98,abs(pupil.y));
            float slitJag=(.27*(n2(float2(d.y*17.+2.3,d.x*9.+5.1))-.5)
                          +.17*(n2(float2(d.y*39.+7.4,d.x*15.))-.5)
                          +.105*(bKey-.5))*tipTaper;
            float edgeJag=lerp(roundJag,slitJag,slit);
            float jaggedBound=max(.04,pupilBoundary*(1.-edgeJag*.55));
            float span=saturate((r-jaggedBound)/max(.21,1-jaggedBound));
            // A wrapped, smooth sector key. Secondary cuts fade with density
            // instead of changing the number or identity of primary bundles.
            float phase=turn*19+.23*sin(5*angle+4*span)+.13*sin(8*angle-5*span);
            float k=floor(phase);
            float id=k-19*floor(k/19);
            float seed=hashAngle(id+.63);
            float local=frac(phase)-.5;
            float key=lerp(.5,seed,1-smoothstep(.26,.5,abs(local)));
            float bank=smoothstep(-.78,.68,sin(4*angle+.6)+.61*sin(7*angle+2.3));
            float root=smoothstep(.08+.45*key,.68,span);
            float fork=smoothstep(.12,.59,span)*(1-smoothstep(.62,.98,span));
            float splitU=abs(local+.054*sin(11*span+angle*5))-.19*fork*key;
            float width=(.055+.20*key)*(.39+.61*root);
            float floorShift=.061*saturate(geometry.x)*dot(gaze,float2(-heading.y,heading.x));
            float groove=splitU-width;
            float recess=groove+floorShift*fork;
            // Approximate physical footprint in turns. No atan2 derivatives.
            float footprint=px*(1+.58*length(gaze)*saturate(geometry.x))/(radius*max(.12,r));
            float aa=.014+1.65*footprint;
            float relief=(.46+.54*bank)*lerp(root,1-smoothstep(.22,.91,span),.74*smoothstep(.62,.79,key));
            float trench=ink(recess,aa)*relief;
            float burr=ink(abs(groove-.035)-.029,aa)*relief*smoothstep(-.12,.13,local);
            // Three landmarks: split upper-left, broken upper-right collar,
            // broad undercut with a copper rib on the lower left.
            float cutA=abs(abs(turn-.105+.009*sin(span*7))-.018*fork)-.009;
            float cutB=abs(turn-.405+.009*span)-.016;
            float cutC=abs(turn-.828-.014*sin(4*span));
            float mark=ink(cutA,.002+.10*footprint)*smoothstep(.08,.51,span)
                      +ink(cutC-.031,.004+.13*footprint)*smoothstep(.20,.75,span);
            float rib=ink(cutC-.002,.001+.10*footprint)*fork;
            float sweepU=turn*53+span*(.42*piston+.57*key-.38);
            float driftR=span+.022*sin(9*angle+span*7)+.018*(key-.5)+.014*heat*sin(clock.x*3.6+angle*5.);
            float cable=ink(abs(frac(sweepU)-.5)-.094,.038+4*footprint);
            float lace=0,crypt=0,cryptLip=0,fibril=0;
            [branch] if(quality>.58) {
                float thread=2*sweepU+.58*sin(driftR*7.7+angle*8);
                lace=ink(abs(frac(thread)-.5)-.085,.06+7*footprint);
                float2 pores=float2(turn*64+.23*sin(span*9+angle*5),span*11+.31*key);
                float2 poreID=floor(pores);
                poreID.x-=64*floor(poreID.x/64);
                float ps=h2(poreID+float2(41,8));
                float2 pc=frac(pores)-.5+float2(.26*(ps-.5),.18*(hashAngle(ps*71)-.5));
                float dPore=length(pc*float2(1.10,.86));
                float enabled=smoothstep(.86-.34*density,1,ps)*fork;
                crypt=ink(dPore-.21,.04+4*footprint)*enabled;
                cryptLip=exp2(-24*abs(dPore-.26))*enabled;
                float strand=turn*137+.53*sin(angle*13+span*12)+.33*key*span;
                fibril=ink(abs(frac(strand)-.5)-.073,.04+10*footprint);
            }
            float narrow=1-smoothstep(.23,.58,pr);
            float band1=driftR-.146-.021*sin(angle*11+span*7);
            float band2=driftR-.328-.039*sin(6*angle+1.4);
            float stop1=smoothstep(-.9,-.08,sin(5*angle+.8)+.37*piston)*smoothstep(-.006,.016,cutB);
            float stop2=smoothstep(-.84,.12,cos(4*angle-.7)-.45*piston)*(.32+.68*narrow);
            float collar=ink(abs(band1)-.027,.009+footprint)*stop1
                        +ink(abs(band2)-.046,.012+footprint)*stop2;
            float lip=exp2(-57*abs(band1-.048))*stop1+exp2(-41*abs(band2+.070))*stop2;
            // A second cut runs in from the outer rim and breaks short
            // of the collar. Its rhythm is independent of the split bundle.
            float outer=nick(37*turn+.22*piston+.37*key,r,18.3,.047+3*footprint,37);
            float tissue=smoothstep(.0,.045,span);
            float grain=(.41+.59*bank)*(.46+.54*density)*(1-smoothstep(.012,.036,footprint));
            float detail=grain*(.66*cable+.43*lace+.29*fibril);
            // Textured stromal clefts right along the ragged pupil edge (no smooth ring!)
            float rimCleft=smoothstep(.16,.0,span)*(.48+.52*irisN2)*saturate(.42+.58*cable+.45*(1-bKey));
            // Partial retention at peak stress/slit keeps fibers, pores & contrast alive!
            float bodyCuts=(1.01*trench+.86*mark+.73*collar+outer*(.32+.51*bank))*lerp(1.,.52,smoothstep(.22,1.,heat));
            float fine=(detail+.84*crypt)*lerp(1.,.42,smoothstep(.16,.95,heat));
            float dark=saturate((bodyCuts+fine)*tissue+rimCleft*.56);
            float limbus=smoothstep(.86+.10*key,1.022,r)*lerp(1.,.58,smoothstep(.40,1.,heat));
            float core=1.02+.14*bank+.17*key-.44*exp2(-19*span)-.23*span*span;
            float hotCore=(.98+.14*bank+.13*key-.18*r*r)*(1-.56*limbus);
            float radiance=lerp(core*(1-.82*limbus),hotCore,heat*heat*.62)*(1-.93*dark);
            float glimmer=(.44*lip+.64*burr+.82*rib+.41*cryptLip+.16*detail)*tissue
                          *lerp(1.,.46,smoothstep(.20,1.,heat));
            float collarWave=(.022*idleLife()*sin(3*angle+clock.x*1.1)+.016*shake*sin(9*angle-clock.x*14))*(1-.40*slit);
            float pd=pupilDist-1.+edgeJag+collarWave;
            float hole=ink(pd,.007+px/(radius*max(axes.x,.08)));
            surfaceMasks.w=ink(abs(pd)-.10,.045)*(1-hole);
            surfaceMasks.x=(1-hole)*ink(r-1,a*2);
            disc=(red*radiance+lerp(red,gold,.55)*glimmer*(.48+.92*color.w))*(1-hole);
            // A narrow inner bevel is lit at its rim only. Do not lift the
            // black core with a gray fill; the center spark is independently layered.
            float innerBevel=hole*exp2(-23*abs(pupilDist-.91));
            disc+=red*.070*innerBevel*(.54+.46*sin(angle+.82));
            // Cool the same fractured coal as idle settles. No event history
            // in b0/b1: reactivation follows activity, not a periodic clock.
            float ember=0;
            [branch] if(hole>.001) {
                float2 bed=d-float2(.038,-.012);
                float2 cells=bed*float2(48,55);
                cells.x+=floor(cells.y)*.37;
                float seedCoal=h2(floor(cells)+13);
                float2 coal=bed+.018*(seedCoal-.5);
                float cooling=smoothstep(.03,.61,idleLife());
                float fuel=smoothstep(.391,.524,pr)*(1-cooling)*(1-slit);
                float rim=length(coal*float2(.91,1.08));
                float cracks=min(abs(coal.x+.42*coal.y+.028+.014*sin(coal.y*36)),
                                 abs(coal.y-.049-.33*coal.x+.014*sin(36*coal.x)));
                float temp=.183-rim+.073*(seedCoal-.51);
                float crescent=abs(length(coal+float2(.031,.01))-.116);
                temp=max(temp,(.056-crescent)*2.65-.32*saturate(.17-coal.x*3));
                float islands=smoothstep(.004,.016,cracks)*smoothstep(-.012,.012,temp-.18*(1-fuel));
                float spark=ink(length(bed-float2(.014,-.028))-.017,.003+px/radius);
                ember=max(islands*(.47+.48*seedCoal)*smoothstep(.0,.21,fuel),spark*.78);
                ember*=hole*(1-smoothstep(.67,.92,pupilDist))*(1-.94*slit);
                disc+=red*ember*.84;
            }
            disc=lerp(disc,reflectionGold*1.12,glint*.90);
            disc+=reflectionGold*(flare*.29*color.w+opticalVeil);
            reflection=max(reflection,saturate(glint+.26*flare+opticalVeil)*open);
            reflection=max(reflection,ember*.62);
            // Delicate darkening against the upper aperture, not a second black ring.
            disc*=lerp(.55,1,smoothstep(.002,.049+.135*arch,y-upper));
            float rimLight=saturate(-dot(heading,gaze))*saturate(geometry.x);
            disc+=reflectionGold*spec*exp2(-81*abs(r-.951))*rimLight*.75*(1-anger);
        }
        float ring=ink(r-1+rag*.48,a*2.3);
        surfaceMasks.y=open*(1-ring);
        surfaceMasks.x*=open;
        surfaceMasks.w*=open;
        surfaceMasks.z=shell*(1-open);
        surfaceUV=lerp(scleraUV,surfaceUV,ring);
        field=lerp(field,reflectionGold*1.12,glint*.79)+reflectionGold*(flare*.21*color.w+opticalVeil);
        reflection=max(reflection,saturate(glint+.26*flare)*open);
        col=lerp(col,lerp(field,disc,ring),open);
        float film=exp2(-83*abs(y-upper-.012*arch))*blinkActivity*arch*open;
        col+=reflectionGold*film*(.16+.20*chisel);
        reflection=max(reflection,film*.44);
    }
    float print=1-resolved*(.09+.46*wear)*(1-tooth)*(.67+.33*patina);
    float seam=abs(frac(grid.y)-.50);
    float scan=1-resolved*lerp(.43,.29,open)*smoothstep(.23,.48,seam);
    print=lerp(print,1,open*.24);
    [branch] if(quality>.9 && resolved>0) {
        float glyph=typeInk(p,pitch/1.5,px);
        float detail=smoothstep(3,7,pitch/px);
#if ART_DIRECTION == 2
        print*=lerp(1,.17+1.29*glyph,detail);
#else
        float opticalRegion=saturate(surfaceMasks.x+surfaceMasks.w+reflection);
        print*=lerp(1,lerp(.71,.91,opticalRegion)+lerp(.57,.16,opticalRegion)*glyph,detail);
#endif
    }
    uint bits=(uint)round(max(0,material3.z));
    float replacement=saturate(dot(surfaceMasks,float4((bits&1u)!=0u?1.:0.,(bits&2u)!=0u?1.:0.,(bits&4u)!=0u?1.:0.,(bits&8u)!=0u?1.:0.)));
    replacement=lerp(replacement,(bits&16u)!=0u?1.:0.,reflection)*step(.5,material0.x)*saturate(material1.w);
    float authored=lerp(print*scan,1,replacement);
    float3 light=col*(authored+.06*color.w)+col*col*color.w*(.14+.10*halo);
    light=finishMaterial(light,p,surfaceUV,px,surfaceMasks,reflection);
    return float4(saturate(light*(1-.48*clock.z)*(1-smoothstep(.80,.995,clock.z))),1);
}

// Five independent plates. Shared lens coordinates are local to the moving iris.
float groove(float h,float width,float aa) { return ink(abs(frac(h)-.5)-width,aa); }
float4 expose(float3 light,float lid) {
    return float4(saturate(light*(1-smoothstep(.76,.995,clock.z))),1);
}
float wrapHash(float k,float period) {
    float w=k-period*floor(k/max(period,1));
    return hashAngle(w+1.37);
}
float2 lens(float2 p, float2 travel, float radius) {
    float2 d=globeUV(p,travel,radius);
    float s=shape.w;
    d*=1-.078*s;
    d.x+=s*s*.018*sin(14*d.y+clock.x*32);
    d+=.010*pulseLife(.4)*float2(sin(6*d.y),cos(5*d.x));
    return d;
}
float2 lensCalm(float2 p, float2 travel, float radius) {
    float2 d=globeUV(p,travel,radius);
    d*=1-.078*shape.w;
    d+=.010*pulseLife(.4)*float2(sin(6*d.y),cos(5*d.x));
    return d;
}
float pupilMask(float2 d,float width,float height,float px) {
    float2 axes=lerp(width.xx,float2(.14*width+.027,height),shape.x);
    float2 q=d/max(axes,.001);
    return ink(length(q)+.31*shape.x*abs(q.y)-1,.012+px*5);
}
float2 pupilGlassUV(float2 disc,float2 glass,float2 offset) {
    float slit=saturate(shape.x);
    return lerp(disc,glass,.19*(1-.78*slit))+offset*float2(1-.80*slit,1-.26*slit);
}
float pupilSpark(float2 u,float hole,float radius,float phase,float px) {
    float slit=saturate(shape.x);
    float bright=saturate(.87+.16*pulseLife(phase)+.12*shape.w*sin(clock.x*17+phase));
    return hole*ink(length(u)-radius*(1-.42*slit),.011+px*2.6)*bright*(1-.42*slit);
}
float slitSpan(float2 d,float width,float height,float rimR) {
    float slit=saturate(shape.x);
    float2 axes=lerp(width.xx,float2(.14*width+.027,height),slit);
    float2 h=normalize(d+float2(1e-7,0));
    float2 rh=h/max(axes,.001);
    float bound=1/max(.1,length(rh)+.31*slit*abs(rh.y));
    return saturate((length(d)-bound)/max(.05,rimR-bound));
}
// Compact 3x5 glyph helper for Terminal outbound text streams (distinct from typeInk)
float termGlyph(float2 uv,float seed,float aa) {
    uint g=(uint)(h2(floor(uv)+seed*17.3)*11.999);
    uint bits=g==0?31599u:(g==1?29647u:(g==2?1488u:(g==3?1040u:(g==4?23530u:(g==5?31727u:(g==6?29263u:(g==7?11114u:(g==8?23290u:(g==9?4681u:(g==10?10922u:31207u))))))))));
    float2 m=frac(uv)*float2(4,6);
    uint2 c=(uint2)floor(m);
    float on=(c.x<3&&c.y<5)?float((bits>>(c.y*3u+c.x))&1u):0.;
    float2 f=abs(frac(m)-.5);
    return on*(1-smoothstep(.34,.50+aa,max(f.x,f.y)));
}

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

// Void. The shell lives in wallpaper space. Only the compact object, its
// inclined disk and the origin of the light deflection follow the gaze.
static const float VOID_TAU = 6.28318530718;

float2 voidTurn(float2 v, float angle) {
    float s,c; sincos(angle,s,c);
    return v*c + float2(-v.y,v.x)*s;
}

float voidLine(float distance, float width) {
    float q=distance/width;
    return exp2(-q*q);
}

// A sparse lens-plane catalogue. Each cell has a permanent position and
// luminosity. Broaden undersampled points instead of letting them wink out.
float voidStars(float2 sky, float2 tangent, float scale, float px, float stretch, float density) {
    float2 tile=sky*scale;
    float2 id=floor(tile);
    float seed=h2(id+1.91);
    if(seed>density) return 0.;
    float2 cell=frac(tile)-.5;
    float2 v=cell-(float2(h2(id+2.7),h2(id+6.5))-.5)*.51;
    v-=tangent*(dot(v,tangent)*stretch);
    float mass=h2(id+7.82);
    float size=.018+.035*mass*mass;
    float w2=size*size+min(.006,px*px*scale*scale*.40);
    float d=dot(v,v)/w2;
    float star=exp2(-d)+.099*exp2(-d*.13);
    float flare=exp2(-19.*length(v)-61.*min(abs(v.x),abs(v.y)));
    float edge=1.-smoothstep(.38,.5,max(abs(cell.x),abs(cell.y)));
    return edge*(star+.84*flare*smoothstep(.86,1.,mass))*(.19+mass*mass)*min(1.,1.4*size*size/w2);
}

// A particle's identity is its Lagrangian band and angular sector. Moving
// the bands through the horizon advects the catalogue, never re-seeds it.
// The derivative of log(radius) increases angular speed during infall.
// Both clocks advance by whole multiples of 64 bands at their wrap points.
float voidOrbit(float2 ray, float travel, float spin, float bands, float sectors,
                float tide, float px, float density, bool moons) {
    float r=length(ray);
    float lane=r*bands+travel;
    float b=floor(lane);
    float radius=(b+.5-travel)/bands;
    float a=atan2(ray.y,ray.x+1e-7)-spin+2.65*log(max(.12,radius+.09));
    float arc=a*(sectors/VOID_TAU);
    float2 id=float2(b,floor(arc));
    id-=floor(id/float2(64.,sectors))*float2(64.,sectors);
    float key=h2(id+bands);
    if(key>density) return 0.;
    float mag=h2(id+18.3);
    float2 cell=frac(float2(lane,arc))-.5;
    float edge=1.-smoothstep(.40,.5,max(abs(cell.x),abs(cell.y)));
    float dr=(cell.x-(h2(id+3.1)-.5)*.52)/bands;
    float da=(cell.y-(h2(id+8.8)-.5)*.32)*(VOID_TAU/sectors)*radius;
    float2 q=float2(dr,da);
    float size=(moons?.0017:.00085)*(1.+1.55*mag*mag);
    float width=sqrt(size*size+px*px*.54);
    [branch] if(moons && mag>.967) {
        // The small dark satellite is lit from the focus, on its inward limb.
        float rad=.010+.007*h2(id+2.453);
        float d=length(q);
        float rim=ink(d-rad,px);
        float shade=ink(length(q-float2(.54,.18)*rad)-rad*.97,px);
        return edge*(rim*(.053+.97*(1.-shade))+.085*voidLine(d-rad,.004))*saturate(rad/px);
    }
    // Finite, one-sided tail in the co-moving frame. Shorten it before a
    // sector wall. At rest even the nearest points resolve as round stars.
    float trail=min(.23*radius*VOID_TAU/sectors,(moons?.043:.024)*tide);
    float back=clamp(-da,0.,trail);
    float2 delta=q+float2(-.30,1.)*back;
    float falloff=exp2(-dot(delta,delta)/(width*width)-3.4*back/max(trail,.0001));
    float core=exp2(-dot(q,q)/(width*width));
    float halo=exp2(-.09*dot(q,q)/(width*width));
    return edge*(max(core,falloff*.72)+.12*halo)*(.24+mag*mag)*min(1.,1.45*size/width);
}

// Inverse ray map of the emitting annulus. The far face climbs over the
// shadow, the near face is foreshortened below it. An inner, thinner image
// winds around the photon orbit. All three are occulted by the same core.
float voidAccretion(float2 dir, float r, float horizon, float angle, float tilt,
                     float spin, float tide, float heat, float px, out float photon) {
    float2 v=voidTurn(dir,angle);
    float gap=r-horizon;
    float beam=.46+.97*smoothstep(-.86,.94,-v.x);
    float farFace=smoothstep(-.08,.43,-v.y);
    float opening=tilt*(1.-.62*v.y);
    float2 plane=float2(v.x,v.y/opening);
    float slope=length(plane);
    float nearLens=horizon*horizon/r;
    float diskR=length(plane*float2(r-.66*nearLens,r-nearLens));
    float orbit=atan2(plane.y,plane.x+1e-7);
    float flareAngle=orbit-spin;
    float2 co=float2(cos(flareAngle),sin(flareAngle));
    float inner=horizon*1.13;
    float outer=.99-.19*tide;
    float mask=smoothstep(inner*.72,inner*1.12,diskR)*(1.-smoothstep(inner*1.14,outer,diskR));
    float emission=0.;
    [branch] if(mask>0.) {
        // Correlated cloud banks and narrow, wound plasma striations.
        float2 stream=voidTurn(co,log(max(.08,diskR))*2.7);
        float cloud=n2(stream*2.7+float2(5.4*diskR,2.1));
        float vein=n2(stream*4.2+float2(13.*diskR+cloud,8.4));
        float rho=diskR+.025*(cloud-.5)+.013*(vein-.5);
        float band=n2(float2(rho*38.,cloud+co.y*2.7));
        float ripple=sin(138.*rho+3.*vein+2.*co.x);
        float aa=saturate(1.31-95.*px*slope);
        float filaments=lerp(.43,band*band+.41*smoothstep(.05,1.,ripple),aa);
        float clumps=(.31+1.25*cloud)*(.25+1.11*vein);
        float innerWall=voidLine(rho-inner*1.13,.024+px*slope);
        float flame=smoothstep(.56,.84,cloud)*smoothstep(.44,.80,vein);
        float grain=n2(stream*14.+float2(diskR*31.,cloud*4.));
        emission=mask*(.07+clumps*(.21+1.08*filaments)+.51*innerWall+1.23*flame);
        emission*=(.64+.42*farFace)*(.54+.84*lerp(.5,grain,aa));
    }
    float2 az=voidTurn(v,-spin*.5);
    float flicker=n2(az*4.8+9.);
    float caustic=.009+horizon*(.067+.19*farFace)*v.y*v.y;
    float fold=voidLine(gap-caustic*(.90+.13*flicker),max(.0022,px)+.004*farFace);
    float arch=exp2(-abs(gap-caustic)*49.)*(.21+.79*farFace);
    float thin=max(.0021+.0017*flicker,px*.91);
    photon=voidLine(gap-thin*1.17,thin)*(.48+.62*beam);
    float near=exp2(-gap*76.);
    // Hot foreshortened mid-plane and a cooler, translucent height profile.
    float z=abs(v.y*r);
    float planeFade=smoothstep(.036,.16,gap)*(1.-smoothstep(.34,1.05,r));
    float equator=(.92*exp2(-151.*z)+.17*exp2(-24.*z))*planeFade;
    float knots=smoothstep(.52,.92,flicker)*(.36+.64*farFace);
    float light=emission+.37*fold+.18*arch+equator*(.61+.56*flicker);
    light*=beam*(.9+.68*heat+.32*tide);
    light+=(photon*1.09+near*.58)*(.30+.72*beam+.91*knots);
    return light;
}

// Two fixed, pointed arches and their stratified outer filaments are sampled
// through the same inverse tidal map as the gas. No gaze in the rest contour.
float voidShell(float2 uv, float2 flow, float tide, float px, out float inside, out float glint) {
    float2 e=voidTurn(uv,.19);
    float x=e.x/1.055;
    float y=e.y+.025*x*(1.-x*x);
    float h=(.505-.021*y)*(1.-x*x)*(1.+.15*x*x);
    float d=(abs(y)-h)*rsqrt(1.+x*x);
    inside=ink(d,.046);
    float uvY=lerp(d,y,smoothstep(.87,1.16,abs(x)));
    float strand=n2(float2(x*4.6,uvY*10.+2.*y)+flow*.46);
    float pool=n2(float2(x*10.+strand,uvY*24.+3.*y)-flow*.6);
    float knot=n2(float2(x*23.,uvY*56.)+pool*1.8+flow*.71);
    float rim=d+.016*(strand-.5)+.005*(pool-.5);
    float width=max(.0024,.96*px);
    float tip=1.-smoothstep(.82,1.055,abs(x));
    float bias=.45+.59*smoothstep(-.37,.38,x*y*3.5);
    float light=(.29+1.25*strand*pool+.24*knot)*(.65+.63*bias);
    float glintA=voidLine(rim,width+.002*strand);
    float glintB=voidLine(rim-.008-.027*strand*strand,width*.84);
    glint=(glintA*1.08+glintB*(.16+.50*pool))*tip;
    float corona=exp2(-abs(rim)*50.)*.44+exp2(-abs(rim)*13.)*.18;
    float folds=d+.12*(strand-.5)+.048*(pool-.5);
    float wisp1=voidLine(folds-.084,width+.002);
    float wisp2=voidLine(folds+.064,width+.004);
    float vapor=exp2(-abs(d)*9.)*(.025+.48*pool*pool*knot);
    float silk=(wisp1*.32+wisp2*.21)*(.24+.76*knot)*tip;
    float tail=exp2(-abs(y)*24.-abs(abs(x)-.955)*9.)*(.21+.53*pool);
    return ((glint+corona*tip)*light+(silk+vapor)*(.46+.54*tip)+tail)*(.96+.52*tide);
}

float4 voidPlate(float2 p, float px, float lid) {
    if(clock.z>=.995 || lid<.006) return float4(0,0,0,1);
    float tide=saturate(clock.y);
    // Exact half-extents in renderer::effect_scissor, with a soft black guard.
    float2 box=.56*p/(float2(.66,.44)+float2(.48,.24)*tide);
    float edge=lerp(dot(box*box,box*box),dot(box,box),.52);
    [branch] if(edge>=1.) return float4(0,0,0,1);
    float fade=(1.-smoothstep(.34,1.,edge))*smoothstep(.006,.22,lid)*(1.-smoothstep(.76,.995,clock.z));

    // Measure the spring's displacement along the fixed axes of the shell.
    // Ease into the inset ellipse without changing the bearing or moving the
    // focus when the pupil contracts. At least .30 remains for a .284 shadow.
    float2 g=motion.xy/max(1.,length(motion.xy));
    float2 center=g*float2(.50,.21);
    float reachRatio=length(voidTurn(center,.19)/float2(.49,.17));
    float over=max(0.,reachRatio-.90);
    center*=1.-over*over/(max(.001,reachRatio)*(.10+over));
    float2 rel=p-center;
    float r=length(rel);
    float horizon=clamp(.157+.229*motion.z,.168,.284);
    [branch] if(r<=horizon) return float4(0,0,0,1);
    float2 dir=rel/r;
    float gap=r-horizon;
    float depth=saturate(geometry.x);
    float heat=max(tide,smoothstep(.265,.78,max(shape.w,shape.x*.62)));
    float energy=material3.w;
    float t=clock.x;
    float spin=t*(VOID_TAU/16.)+energy;
    float2 flow=float2(cos(spin*.5),sin(spin*.5));
    float density=saturate(effects.y);
    float3 silver=lerp(color.rgb*float3(.91,.99,1.16),float3(.81,.88,1.),.32);
    float3 flame=float3(1.37,.405,.056);
    float3 lit=lerp(silver,flame,heat);
    float3 gas=lerp(silver*float3(.45,.59,.84),float3(.98,.169,.020),heat);

    // Inverse mapping: move a sample outwards and backwards along the orbit.
    // The horizon is a fixed point. Radial magnification rises sharply near
    // it, differential rotation winds the two lids into separate tidal arms.
    float falloff=rcp(1.+2.65*gap*gap);
    float drag=tide*falloff;
    float deflect=drag*.585*gap/(gap+.096);
    float twist=tide*1.51/(1.+16.*gap*gap);
    float2 ray=voidTurn(dir,-twist);
    float2 pulled=p+(ray-dir)*r+ray*deflect;
    float aa=px*(1.+drag*.50);
    float lens=(.80+.19*depth)*horizon*horizon/r;
    float2 sky=center+ray*(r+deflect*.83-lens);
    float2 tangent=float2(-ray.y,ray.x);
    float lensArc=saturate(lens/r+.36*drag);
    float3 rgb=0.;
    float starlight=0.;
    [branch] if(clock.w>.38) {
        starlight=voidStars(sky,tangent,17.,aa,.63*lensArc,.11+.19*density);
        [branch] if(clock.w>.62) {
            float2 deep=center+voidTurn(dir,-.61*twist)*(r+.51*deflect-lens*.92);
            starlight+=.49*voidStars(deep+3.46,tangent,37.,aa,.48*lensArc,.13+.14*density);
        }
    }
    // A wide, irregular stream of gas and its dark lanes. The static outer sky
    // only bends locally. The moving coordinate is periodic over the clock wrap.
    float2 w=voidTurn(sky,.19);
    float billow=n2(w*float2(2.7,4.6)+flow*.24);
    float mist=n2(w*float2(5.8,11.3)+billow*2.7-flow*.44);
    float cloud=smoothstep(.22,.91,.52*billow+.48*mist);
    float reach=exp2(-3.8*abs(w.y+.11*sin(w.x*5.+billow)));
    float grains=clock.w>.52 ? n2(w*float2(17.,29.)+float2(mist*3.1,billow)) : .5;
    float lane=cloud*(.48+grains*grains*1.94);
    rgb+=gas*lane*(.028+.15*reach)*(.32+.60*falloff+drag*1.11);
    rgb+=lerp(float3(.82,.90,1.),lit,.40+.55*drag)*starlight*(.57+.89*lensArc);
    float iris=0., inside=0., glint=0., photon=0.;
    [branch] if(r<1.6) {
        // Two inclined orbital families with independent drift, pitch and
        // acceleration. Only phase is integrated; elapsed time never scales
        // with click amplitude. The fade is in screen radius, before the cut.
        float dust=0.;
        float2 orbit=voidTurn(rel,.40);
        float phase=energy/VOID_TAU;
        float advect=t*(1./8.)+phase*6.;
        float2 orbitP=orbit*float2(1.,1.28);
        float2 innerP=voidTurn(rel,-.54)*float2(1.,1.68);
        [branch] if(clock.w>.35) {
            dust=voidOrbit(orbitP,advect,spin*.5,9.,24.,drag,px,.19+.29*density,true);
            [branch] if(clock.w>.58) {
                dust+=.76*voidOrbit(innerP,advect*2.,spin*.75,18.,40.,drag,px,.18+.21*density,false);
            }
        }
        dust*=smoothstep(0.,.016,gap)*(1.-smoothstep(.82,1.58,r));
        rgb+=dust*lerp(silver,float3(1.8,.95,.32),heat)*(.94+1.24*drag);
    }
    [branch] if(abs(pulled.x)<1.76 && abs(pulled.y)<1.25) {
        float shell=voidShell(pulled,flow,tide,aa,inside,glint);
        shell*=(1.-smoothstep(1.36,1.75,abs(pulled.x)))*(1.-smoothstep(.91,1.24,abs(pulled.y)));
        rgb+=lit*shell+lerp(silver,float3(1.,.87,.39),heat)*glint*glint*.65;
    }
    [branch] if(r<1.28) {
        float diskAngle=.38-.074*depth*g.x+.017*flow.y*shape.y;
        float tilt=.139+.033*g.y*depth-.021*tide;
        float disk=voidAccretion(dir,r,horizon,diskAngle,tilt,spin,tide,heat,px,photon);
        // Long, varying-pitch streamlines wrap into the horizon. Acceleration
        // shears the small structures more than the broad cloud underneath.
        float2 stream=voidTurn(ray,1.85*log(r)-spin*.5);
        float2 cloudUV=stream*float2(3.1,3.8)+float2(3.7*r,1.9*r);
        float curl=n2(cloudUV);
        float fibril=n2(stream*12.+float2(9.*r+curl*2.,6.1*r));
        float vein=n2(stream*28.+float2(22.*r+fibril,19.*r+curl));
        float swirl=pow(saturate(.49*curl+.34*fibril+.17*vein),3.);
        iris=(1.-smoothstep(.38,1.16,r))*(.21+.79*inside);
        float plume=(.08+.96*swirl)*(1.+.48*vein)*(.41+.72*drag);
        float threads=smoothstep(.50,.90,curl)*fibril*fibril*(.16+.84*vein);
        float grain=clock.w>.62 ? n2(stream*48.+float2(32.*r+vein,19.*r+curl)) : .5;
        float detail=effects.x*saturate(1.33-94.*px/r);
        rgb+=iris*(gas*plume+lit*threads*(.73+.87*tide))*(1.+detail*(grain-.5));
        float flameTip=smoothstep(.55,1.52,disk);
        rgb+=lerp(lit,lerp(silver,float3(1.55,.92,.35),heat),flameTip)*disk;
        rgb+=lerp(silver,float3(1.,.96,.68),heat)*photon*.58;
    }
    // Tone map only emitted light. Apply the occultation after the optional
    // surface material too, so no moon, thread or glint can light the cavity.
    rgb=1.-exp2(-rgb*(1.56+.64*color.w));
    float4 zones=float4(iris,inside,0.,ink(abs(gap-.018)-.034,.012));
    rgb=finishMaterial(rgb,p,rel,px,zones,saturate(glint+photon));
    return float4(saturate(rgb)*fade*smoothstep(0.,px,gap),1.);
}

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
    bool termEjectOn=particleMeta.z==2. ? particleMeta.x>.5 :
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
