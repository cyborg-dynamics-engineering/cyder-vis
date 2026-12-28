//! Transport egui meshes directly. The binary payload contains texture updates
//! followed by each mesh's 20-byte vertices (xy, uv, RGBA) and u32 indices.
//! A length-prefixed JSON header describes the ranges. All words are LE.
use egui::{
    Color32, Context, CursorIcon, FullOutput, ImageData, OutputCommand, TextureId, ViewportId,
    epaint::Primitive,
};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Painter {
    textures: HashMap<TextureId, (usize, Vec<Color32>)>,
}

#[derive(Serialize, Default)]
struct Header {
    textures: Vec<Texture>,
    meshes: Vec<Mesh>,
    free: Vec<u64>,
    delay: u128,
    cursor: &'static str,
    copy: Option<String>,
    link: Option<String>,
}

#[derive(Serialize)]
struct Texture {
    id: u64,
    pos: Option<[usize; 2]>,
    size: [usize; 2],
}

#[derive(Serialize)]
struct Mesh {
    texture: u64,
    clip: [f32; 4],
    vertices: usize,
    indices: usize,
}

fn id(texture: TextureId) -> u64 {
    match texture {
        TextureId::Managed(n) => n * 2,
        TextureId::User(n) => n * 2 + 1,
    }
}

fn cursor(icon: CursorIcon) -> &'static str {
    match icon {
        CursorIcon::PointingHand => "pointer",
        CursorIcon::Grab => "grab",
        CursorIcon::Grabbing => "grabbing",
        CursorIcon::Text => "text",
        CursorIcon::Crosshair => "crosshair",
        CursorIcon::ResizeHorizontal | CursorIcon::ResizeColumn => "ew-resize",
        CursorIcon::ResizeVertical | CursorIcon::ResizeRow => "ns-resize",
        CursorIcon::ResizeNeSw => "nesw-resize",
        CursorIcon::ResizeNwSe => "nwse-resize",
        CursorIcon::NotAllowed => "not-allowed",
        CursorIcon::Move => "move",
        CursorIcon::Wait => "wait",
        CursorIcon::None => "none",
        _ => "default",
    }
}

impl Painter {
    pub fn encode(&mut self, ctx: &Context, output: FullOutput, fresh: bool) -> Vec<u8> {
        let mut header = Header {
            delay: output.viewport_output[&ViewportId::ROOT]
                .repaint_delay
                .as_millis()
                .min(250),
            cursor: cursor(output.platform_output.cursor_icon),
            ..Default::default()
        };
        for command in output.platform_output.commands {
            match command {
                OutputCommand::CopyText(text) => header.copy = Some(text),
                OutputCommand::OpenUrl(url) if url.url.starts_with("https://") => {
                    header.link = Some(url.url)
                }
                _ => {}
            }
        }
        let mut data = Vec::new();
        let mut texture = |key, pos, size, pixels: &[Color32]| {
            header.textures.push(Texture {
                id: id(key),
                pos,
                size,
            });
            for p in pixels {
                data.extend_from_slice(&p.to_array());
            }
        };
        // A page reload loses the GPU textures. Replay our latest atlas before
        // applying the current frame's incremental font changes.
        if fresh {
            for (&key, (width, pixels)) in &self.textures {
                texture(key, None, [*width, pixels.len() / width], pixels);
            }
        }
        for (key, delta) in output.textures_delta.set {
            let ImageData::Color(image) = delta.image;
            texture(key, delta.pos, image.size, &image.pixels);
            if let Some([x, y]) = delta.pos {
                let (width, pixels) = self
                    .textures
                    .get_mut(&key)
                    .expect("egui allocated a texture before updating it");
                for (i, row) in image.pixels.chunks(image.width()).enumerate() {
                    let offset = (y + i) * *width + x;
                    pixels[offset..offset + row.len()].copy_from_slice(row);
                }
            } else {
                self.textures
                    .insert(key, (image.width(), image.pixels.clone()));
            }
        }
        for primitive in ctx.tessellate(output.shapes, output.pixels_per_point) {
            let Primitive::Mesh(mesh) = primitive.primitive else {
                continue;
            };
            let rect = primitive.clip_rect;
            header.meshes.push(Mesh {
                texture: id(mesh.texture_id),
                clip: [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
                vertices: mesh.vertices.len(),
                indices: mesh.indices.len(),
            });
            data.reserve(mesh.vertices.len() * 20 + mesh.indices.len() * 4);
            for v in mesh.vertices {
                for n in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
                    data.extend_from_slice(&n.to_le_bytes());
                }
                data.extend_from_slice(&v.color.to_array());
            }
            for index in mesh.indices {
                data.extend_from_slice(&index.to_le_bytes());
            }
        }
        for key in output.textures_delta.free {
            self.textures.remove(&key);
            header.free.push(id(key));
        }
        let mut packet = vec![0; 4];
        serde_json::to_writer(&mut packet, &header).unwrap();
        packet.resize(packet.len().next_multiple_of(4), b' ');
        let length = packet.len() as u32;
        packet[..4].copy_from_slice(&length.to_le_bytes());
        packet.extend(data);
        packet
    }
}
