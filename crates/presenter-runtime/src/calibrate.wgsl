// Corners use the reference editor's positive-outward directions.
// All sampling coordinates are normalized. The source is premultiplied RGBA.
struct Params {
    rgb_gamma: vec4f,
    black_blend: vec4f,
    region: vec4f,
    top: vec4f,
    bottom: vec4f,
    source: vec4f,
    left_edge: vec4f,
    right_edge: vec4f,
    edge_levels: vec4f,
};
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> p: Params;

@vertex
fn vertex(@builtin(vertex_index) index:u32)->@builtin(position) vec4f {
    let x=f32((index<<1u)&2u);
    let y=f32(index&2u);
    return vec4f(x*2.0-1.0,y*2.0-1.0,0.0,1.0);
}

fn determinant2(a:vec2f,b:vec2f)->f32{return a.x*b.y-a.y*b.x;}
fn edge_level(distance:f32, params:vec4f, levels:vec2f) -> f32 {
    if params.x<=0.0 || distance>=params.x {return 1.0;}
    let v=clamp((distance/params.x-0.5)/max(params.z,0.001)+0.5,0.0,1.0);
    // Complementary curves keep the sum of neighbouring projectors at one
    // when the controls on both sides have the same default levels.
    let a=pow(v,params.y);
    let b=pow(1.0-v,params.y);
    let level=pow(a/max(a+b,0.0001),exp2(-params.w));
    return mix(levels.y,levels.x,level);
}
@fragment
fn fragment(@builtin(position) pos:vec4f)->@location(0) vec4f {
    let point=pos.xy/vec2f(textureDimensions(picture));
    let tl=p.top.xy;
    let u=p.top.zw-tl;
    let v=p.bottom.xy-tl;
    let uv=p.bottom.zw-p.top.zw-p.bottom.xy+tl;
    let local=(point-p.region.xy)/p.region.zw;
    var st=local;
    for(var i=0;i<5;i++){
        let error=tl+u*st.x+v*st.y+uv*st.x*st.y-local;
        let du=u+uv*st.y;
        let dv=v+uv*st.x;
        let d=determinant2(du,dv);
        if abs(d)<0.00001{return vec4f(0.0,0.0,0.0,1.0);}
        st-=vec2f(determinant2(error,dv),determinant2(du,error))/d;
    }
    if any(st<vec2f(0.0)) || any(st>vec2f(1.0)){return vec4f(0.0,0.0,0.0,1.0);}
    let coord=p.source.xy+st*p.source.zw;
    if any(coord<vec2f(0.0)) || any(coord>vec2f(1.0)){return vec4f(0.0,0.0,0.0,1.0);}
    let sample=textureSampleLevel(picture,picture_sampler,coord,0.0);
    let gamma=vec3f(exp2(-p.rgb_gamma.w));
    let black=p.black_blend.x;
    let tint=vec3f(1.0)+p.rgb_gamma.xyz;
    var color=pow(clamp(sample.rgb*tint+vec3f(black),vec3f(0.0),vec3f(1.0)),gamma);
    if p.black_blend.z==1.0{color=clamp(color/max(sample.a,0.001),vec3f(0.0),vec3f(1.0));}
    if p.black_blend.z==3.0{color=vec3f(sample.a);}
    if p.black_blend.y>0.0{
        let fade=smoothstep(0.0,p.black_blend.y,min(st.x,1.0-st.x));
        color*=fade;
    }
    color*=edge_level(st.x,p.left_edge,p.edge_levels.xy);
    color*=edge_level(1.0-st.x,p.right_edge,p.edge_levels.zw);
    return vec4f(color,1.0);
}
