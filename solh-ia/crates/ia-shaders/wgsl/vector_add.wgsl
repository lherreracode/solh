@group(0) @binding(0) var<storage, read> a: array<f32>;
@group(0) @binding(1) var<storage, read> b: array<f32>;
@group(0) @binding(2) var<storage, read_write> salida: array<f32>;

@compute @workgroup_size(64)
fn principal(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    salida[i] = a[i] + b[i];
}
