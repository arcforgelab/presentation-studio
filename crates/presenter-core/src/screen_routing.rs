//! Physical devices, optional key and per-edge calibration for a logical screen.
//! Persist logical screens only. Device windows are expanded by the show process.
use super::*;

pub const MAX_SCREEN_DEVICES: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputRegion {
    #[default]
    Full,
    TwoWide,
    Quadrants,
    ThreeWide,
    Custom,
}
impl OutputRegion {
    pub fn grid(self) -> [u32; 2] {
        match self {
            Self::TwoWide => [2, 1],
            Self::Quadrants => [2, 2],
            Self::ThreeWide => [3, 1],
            _ => [1, 1],
        }
    }
    pub fn tile(self, size: [u32; 2], index: u8) -> Option<[u32; 4]> {
        if matches!(self, Self::Full | Self::Custom) {
            return None;
        }
        let [nx, ny] = self.grid();
        let x = u32::from(index) % nx;
        let y = (u32::from(index) / nx).min(ny - 1);
        let [w, h] = size;
        let (left, top) = (w * x / nx, h * y / ny);
        Some([
            left,
            top,
            (w * (x + 1) / nx - left).max(1),
            (h * (y + 1) / ny - top).max(1),
        ])
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicalDevice {
    pub name: String,
    pub target: OutputTarget,
    pub size: [u32; 2],
    pub region: OutputRegion,
    pub index: u8,
    pub calibration: Calibration,
}
impl Default for PhysicalDevice {
    fn default() -> Self {
        Self {
            name: String::new(),
            target: OutputTarget::Placeholder,
            size: [1920, 1080],
            region: OutputRegion::Full,
            index: 0,
            calibration: Default::default(),
        }
    }
}
impl PhysicalDevice {
    pub fn content_size(&self) -> [u32; 2] {
        self.calibration.target.map_or(self.size, |r| [r[2], r[3]])
    }
    pub fn adjust(&mut self, region: OutputRegion, index: u8) {
        self.region = region;
        self.index = index;
        self.calibration.target = match region {
            OutputRegion::Full => None,
            OutputRegion::Custom => {
                Some(
                    self.calibration
                        .target
                        .unwrap_or([0, 0, self.size[0], self.size[1]]),
                )
            }
            _ => region.tile(self.size, index),
        };
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = [width.clamp(1, 16384), height.clamp(1, 16384)];
        self.adjust(self.region, self.index);
        if let Some([x, y, w, h]) = &mut self.calibration.target {
            *x = (*x).min(self.size[0] - 1);
            *y = (*y).min(self.size[1] - 1);
            *w = (*w).clamp(1, self.size[0] - *x);
            *h = (*h).clamp(1, self.size[1] - *y);
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.calibration.validate()?;
        if self.size.iter().any(|d| !(1..=16384).contains(d))
            || self.name.len() > 1024
            || matches!(&self.target,OutputTarget::System{monitor:Some(id),..} if id.is_empty() || id.len()>1024)
            || self.index >= 4
        {
            return Err("Invalid output device".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ScreenPort {
    pub fill: Option<PhysicalDevice>,
    pub key: Option<PhysicalDevice>,
    // A disconnected slot still has editable colour and geometry.
    pub pending: Calibration,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendCurve {
    #[default]
    Linear,
    Cubic,
    Quadratic,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlendSide {
    pub curve: BlendCurve,
    pub radius: f32,
    pub gamma: f32,
    pub intensity: f32,
    pub black: f32,
}
impl Default for BlendSide {
    fn default() -> Self {
        Self {
            curve: BlendCurve::Linear,
            radius: 1.,
            gamma: 0.,
            intensity: 1.,
            black: 0.,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edge {
    pub width: u32,
    pub left: BlendSide,
    pub right: BlendSide,
}
impl Default for Edge {
    fn default() -> Self {
        Self {
            width: 200,
            left: Default::default(),
            right: Default::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenRouting {
    pub device_name: String,
    pub disabled: bool,
    pub region: OutputRegion,
    pub region_index: u8,
    pub rows: u8,
    pub columns: u8,
    pub key: Option<PhysicalDevice>,
    pub extra: Vec<ScreenPort>,
    pub edges: Vec<Edge>,
}
impl Default for ScreenRouting {
    fn default() -> Self {
        Self {
            device_name: String::new(),
            disabled: false,
            region: OutputRegion::Full,
            region_index: 0,
            rows: 1,
            columns: 1,
            key: None,
            extra: Vec::new(),
            edges: Vec::new(),
        }
    }
}
impl ScreenRouting {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.device_name.len() > 1024
            || self.region_index >= 4
            || self.rows == 0
            || self.columns == 0
            || usize::from(self.rows) * usize::from(self.columns) > MAX_SCREEN_DEVICES
            || self.extra.len() >= MAX_SCREEN_DEVICES
            || self.edges.len() >= MAX_SCREEN_DEVICES
        {
            return Err("Invalid physical screen layout".into());
        }
        for item in &self.extra {
            item.pending.validate()?;
            for device in item.fill.iter().chain(&item.key) {
                device.validate()?;
            }
        }
        if let Some(key) = &self.key {
            key.validate()?;
        }
        for edge in &self.edges {
            if edge.width > 8192
                || [edge.left, edge.right].iter().any(|s| {
                    [s.radius, s.gamma, s.black, s.intensity]
                        .iter()
                        .any(|v| !(0.0..=1.0).contains(v))
                })
            {
                return Err("Invalid edge blend".into());
            }
        }
        Ok(())
    }
}
/// Generated in memory for physical windows only. No driver handles, bindings
/// or per-window coordinates are written back to a document or playlist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenProjection {
    pub owner: String,
    pub logical: [u32; 2],
    pub source: [u32; 4],
    pub left: Option<(u32, BlendSide)>,
    pub right: Option<(u32, BlendSide)>,
    pub key: bool,
}
impl OutputConfig {
    pub fn device_count(&self) -> usize {
        if self.calibration.mode == SplitMode::Single {
            return 1;
        }
        (usize::from(self.routing.rows) * usize::from(self.routing.columns))
            .clamp(1, MAX_SCREEN_DEVICES)
    }
    pub fn configure_grid(&mut self, mode: SplitMode, rows: usize, cols: usize) {
        let cols = cols.clamp(1, MAX_SCREEN_DEVICES);
        let rows = if mode == SplitMode::Grouped {
            rows.clamp(1, MAX_SCREEN_DEVICES / cols)
        } else {
            1
        };
        self.calibration.mode = mode;
        let count = if mode == SplitMode::Single {
            1
        } else {
            cols * rows
        };
        self.routing.columns = if mode == SplitMode::Single {
            1
        } else {
            cols as u8
        };
        self.routing.rows = rows as u8;
        self.routing
            .extra
            .resize_with(count - 1, ScreenPort::default);
        self.routing.edges.resize_with(
            if mode == SplitMode::EdgeBlend {
                count - 1
            } else {
                0
            },
            Edge::default,
        );
        self.calibration.blend = 0;
        self.limit_overlap();
    }
    pub fn limit_overlap(&mut self) {
        let max = self.tile_size()[0] / 2;
        for e in &mut self.routing.edges {
            e.width = e.width.min(max);
        }
    }
    pub fn tile_size(&self) -> [u32; 2] {
        self.calibration
            .target
            .map_or([self.width, self.height], |r| [r[2], r[3]])
    }
    pub fn logical_size(&self) -> [u32; 2] {
        if let Some(projection) = &self.projection {
            return projection.logical;
        }
        let [w, h] = self.tile_size();
        let count = self.device_count() as u32;
        match self.calibration.mode {
            SplitMode::Single | SplitMode::Mirror => [w, h],
            SplitMode::Grouped => [
                w.saturating_mul(self.routing.columns as u32),
                h.saturating_mul(self.routing.rows as u32),
            ],
            SplitMode::EdgeBlend => [
                w.saturating_mul(count)
                    .saturating_sub(
                        self.routing
                            .edges
                            .iter()
                            .take(count.saturating_sub(1) as usize)
                            .map(|e| e.width.min(w / 2))
                            .sum(),
                    )
                    .max(1),
                h,
            ],
        }
    }
    pub fn primary(&self) -> PhysicalDevice {
        PhysicalDevice {
            name: self.routing.device_name.clone(),
            target: self.target.clone(),
            size: [self.width, self.height],
            calibration: self.calibration,
            region: if self.routing.region == OutputRegion::Full
                && self.calibration.target.is_some()
            {
                OutputRegion::Custom
            } else {
                self.routing.region
            },
            index: self.routing.region_index,
        }
    }
    pub fn set_primary(&mut self, mut device: PhysicalDevice) {
        device.calibration.background = self.calibration.background;
        device.calibration.mode = self.calibration.mode;
        self.routing.device_name = device.name;
        self.routing.region = device.region;
        self.routing.region_index = device.index;
        self.width = device.size[0];
        self.height = device.size[1];
        self.target = device.target;
        self.calibration = device.calibration;
        self.limit_overlap();
    }
    pub fn projection_for(&self, slot: usize, key: bool) -> ScreenProjection {
        let [w, h] = self.tile_size();
        let mut projection = ScreenProjection {
            owner: self.id.clone(),
            logical: self.logical_size(),
            source: [0, 0, w, h],
            key,
            ..Default::default()
        };
        match self.calibration.mode {
            SplitMode::Grouped => {
                let cols = self.routing.columns.max(1) as usize;
                projection.source[0] = w * (slot % cols) as u32;
                projection.source[1] = h * (slot / cols) as u32;
            }
            SplitMode::EdgeBlend => {
                let edges = &self.routing.edges;
                projection.source[0] = w * slot as u32
                    - edges
                        .iter()
                        .take(slot)
                        .map(|e| e.width.min(w / 2))
                        .sum::<u32>();
                if slot > 0 {
                    projection.left = edges.get(slot - 1).map(|e| (e.width.min(w / 2), e.right));
                }
                projection.right = edges.get(slot).map(|e| (e.width.min(w / 2), e.left));
            }
            _ => {}
        }
        projection
    }
    pub fn projected_devices(&self) -> Vec<Self> {
        if self.routing.disabled || !self.enabled {
            return vec![];
        }
        if self.device_count() == 1
            && (self.calibration.alpha == AlphaMode::None || self.routing.key.is_none())
            && self.calibration.target.is_none()
        {
            return vec![self.clone()];
        }
        let mut outputs = Vec::new();
        let mut add = |idx: usize, fill: &PhysicalDevice, key: Option<&PhysicalDevice>| {
            for (matte, device) in [(false, Some(fill)), (true, key)] {
                let Some(device) = device else { continue };
                if matte && fill.calibration.alpha == AlphaMode::None {
                    continue;
                }
                let mut out = self.clone();
                if idx != 0 || matte {
                    out.id = format!("{}::{}-{idx}", self.id, if matte { "key" } else { "tile" });
                    out.name = format!(
                        "{} · {} {}",
                        self.name,
                        if matte { "Key" } else { "Output" },
                        idx + 1
                    );
                }
                out.routing = Default::default();
                out.width = device.size[0];
                out.height = device.size[1];
                out.target = device.target.clone();
                out.calibration = fill.calibration;
                out.calibration.target = device.calibration.target;
                out.calibration.background = self.calibration.background;
                out.calibration.mode = self.calibration.mode;
                out.projection = Some(self.projection_for(idx, matte));
                outputs.push(out);
            }
        };
        add(0, &self.primary(), self.routing.key.as_ref());
        for (i, p) in self
            .routing
            .extra
            .iter()
            .take(self.device_count() - 1)
            .enumerate()
        {
            if let Some(fill) = &p.fill {
                add(i + 1, fill, p.key.as_ref());
            }
        }
        outputs
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logical_size_uses_device_region_and_individual_seams() {
        let mut out = OutputConfig::placeholder("test22", ScreenRole::Audience);
        let mut dev = out.primary();
        dev.name = "ekkya22".into();
        dev.resize(1280, 720);
        dev.adjust(OutputRegion::Quadrants, 3);
        out.set_primary(dev.clone());
        assert_eq!(out.name, "test22");
        assert_eq!(out.logical_size(), [640, 360]);
        dev.adjust(OutputRegion::Custom, 0);
        assert_eq!(dev.calibration.target, Some([640, 360, 640, 360]));
        dev.calibration.target.as_mut().unwrap()[2] = 400;
        out.set_primary(dev);
        out.configure_grid(SplitMode::Mirror, 1, 2);
        assert_eq!(out.logical_size(), [400, 360]);
        out.configure_grid(SplitMode::Grouped, 2, 2);
        assert_eq!(out.logical_size(), [800, 720]);
        out.configure_grid(SplitMode::EdgeBlend, 1, 4);
        assert_eq!(out.logical_size(), [1000, 360]);
        out.routing.edges[0].width = 100;
        assert_eq!(out.logical_size(), [1100, 360]);
        assert_eq!(out.projection_for(1, false).source, [300, 0, 400, 360]);
        assert_eq!(out.projection_for(3, false).source, [700, 0, 400, 360]);
        assert_eq!(out.device_count(), 4);
        out.configure_grid(SplitMode::Single, 1, 1);
        assert!(out.routing.extra.is_empty() && out.routing.edges.is_empty());
    }
    #[test]
    fn independent_windows_and_key_are_ephemeral_and_scoped_to_their_owner() {
        let mut out = OutputConfig::placeholder("Screen", ScreenRole::Audience);
        out.enabled = true;
        out.configure_grid(SplitMode::Grouped, 2, 2);
        let mut second = out.primary();
        second.calibration.alpha = AlphaMode::Straight;
        out.routing.extra[0].fill = Some(second);
        out.routing.extra[0].key = Some(PhysicalDevice::default());
        let rendered = out.projected_devices();
        assert_eq!(rendered.len(), 3);
        assert_eq!(
            rendered[1].projection.as_ref().unwrap().source,
            [1920, 0, 1920, 1080]
        );
        assert!(rendered[2].projection.as_ref().unwrap().key);
        let ws = Workspace {
            outputs: vec![out.clone()],
            ..Default::default()
        };
        ws.validate().unwrap();
        assert_eq!(
            serde_json::from_slice::<Workspace>(&serde_json::to_vec(&ws).unwrap())
                .unwrap()
                .outputs,
            ws.outputs
        );
        out.routing.disabled = true;
        assert!(out.projected_devices().is_empty());
    }
}
