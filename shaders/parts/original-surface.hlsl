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
