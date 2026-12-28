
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
