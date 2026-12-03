// The start of mesh.wgsl's view uniform (the same buffer).
struct ViewUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    /// w = display gamma power (0: none).
    params: vec4<f32>,
};
@group(0) @binding(0) var<uniform> view: ViewUniform;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) color:    vec3<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs(in: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = view.view_proj * vec4<f32>(in.position, 1.0);
    o.color = in.color;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // Display Gamma: the grid and lines are shown as the meshes are.
    if (view.params.w > 0.0) {
        return vec4<f32>(pow(max(in.color, vec3<f32>(0.0)), vec3<f32>(view.params.w)), 1.0);
    }
    return vec4<f32>(in.color, 1.0);
}
