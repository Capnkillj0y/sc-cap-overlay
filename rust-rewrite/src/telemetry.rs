//! Read-only projection of the fields consumed by RWR-X 2.6.1.
//! Message presence distinguishes zero from missing data.
use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct FlightState {
    #[prost(bool, tag = "1")]
    pub is_landed: bool,
    #[prost(int32, tag = "2")]
    pub gear: i32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Boost {
    #[prost(float, tag = "3")]
    pub reserves: f32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Instruments {
    #[prost(message, optional, tag = "5")]
    pub boost: Option<Boost>,
    #[prost(float, tag = "7")]
    pub radar_altitude: f32,
    #[prost(float, tag = "8")]
    pub vertical_speed_indicator: f32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Flight {
    #[prost(message, optional, tag = "1")]
    pub state: Option<FlightState>,
    #[prost(message, optional, tag = "3")]
    pub instruments: Option<Instruments>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Power {
    #[prost(bool, tag = "1")]
    pub powerplants: bool,
}
#[derive(Clone, PartialEq, Message)]
pub struct Shields {
    #[prost(float, tag = "1")]
    pub level: f32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Mode {
    #[prost(int32, tag = "1")]
    pub mode: i32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Panel {
    #[prost(int32, tag = "1")]
    pub pwr: i32,
    #[prost(int32, tag = "7")]
    pub radr: i32,
    #[prost(int32, tag = "10")]
    pub misl: i32,
}
#[derive(Clone, PartialEq, Message)]
pub struct State {
    #[prost(string, tag = "2")]
    pub class_name: String,
    #[prost(string, tag = "3")]
    pub manufacturer: String,
    #[prost(message, optional, tag = "7")]
    pub annunciators: Option<Panel>,
    #[prost(message, optional, tag = "8")]
    pub flight: Option<Flight>,
    #[prost(message, optional, tag = "9")]
    pub power: Option<Power>,
    #[prost(message, optional, tag = "10")]
    pub shields: Option<Shields>,
    #[prost(message, optional, tag = "12")]
    pub master_mode: Option<Mode>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Vehicle {
    #[prost(message, optional, tag = "2")]
    pub state: Option<State>,
}
#[derive(Clone, PartialEq, Message)]
pub struct Pod {
    #[prost(int32, tag = "1")]
    pub r#type: i32,
    #[prost(uint32, tag = "2")]
    pub amount: u32,
}
#[derive(Clone, PartialEq, Message)]
pub struct Weapons {
    #[prost(message, repeated, tag = "5")]
    pub countermeasures: Vec<Pod>,
}
#[derive(Clone, PartialEq, Message)]
pub struct WireFrame {
    #[prost(message, optional, tag = "3")]
    pub vehicle: Option<Vehicle>,
    #[prost(message, optional, tag = "4")]
    pub weapons: Option<Weapons>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Annunciator {
    #[default]
    Unspecified,
    Nominal,
    Off,
    MinorFlashing,
    MinorOn,
    MajorFlashing,
    MajorOn,
    Unknown(i32),
}
impl From<i32> for Annunciator {
    fn from(v: i32) -> Self {
        match v {
            0 => Self::Unspecified,
            1 => Self::Nominal,
            2 => Self::Off,
            3 => Self::MinorFlashing,
            4 => Self::MinorOn,
            5 => Self::MajorFlashing,
            6 => Self::MajorOn,
            _ => Self::Unknown(v),
        }
    }
}
impl Annunciator {
    pub fn missile_threat(self) -> bool {
        matches!(self, Self::MajorOn | Self::MajorFlashing)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    pub ship: String,
    pub maker: String,
    pub missile: Annunciator,
    pub radar: Annunciator,
    pub ammo: [Option<u64>; 2],
    pub powered: bool,
    pub shield: Option<f64>,
    pub agl: Option<f64>,
    pub airborne: bool,
    pub vsi: Option<f64>,
    pub boost: Option<f64>,
}
fn fraction(v: f32) -> Option<f64> {
    (0.0..=1.0).contains(&v).then_some(v as f64)
}
impl From<WireFrame> for Frame {
    fn from(wire: WireFrame) -> Self {
        let state = wire.vehicle.and_then(|v| v.state).unwrap_or_default();
        let panel = state.annunciators.unwrap_or_default();
        let flight = state.flight.unwrap_or_default();
        let flight_state = flight.state.unwrap_or_default();
        let instruments = flight.instruments.unwrap_or_default();
        let altitude = instruments.radar_altitude;
        let vsi = instruments.vertical_speed_indicator;
        let mut ammo = [None, None];
        for pod in wire.weapons.unwrap_or_default().countermeasures {
            if let 1..=2 = pod.r#type {
                let count = ammo[(pod.r#type - 1) as usize].get_or_insert(0_u64);
                *count += pod.amount as u64;
            }
        }
        Self {
            ship: state.class_name,
            maker: state.manufacturer,
            missile: panel.misl.into(),
            radar: panel.radr.into(),
            ammo,
            powered: state
                .power
                .map_or(matches!(panel.pwr, 1 | 3 | 4 | 5 | 6), |v| v.powerplants),
            shield: if state.master_mode.is_some_and(|m| m.mode == 1) {
                None
            } else {
                state.shields.and_then(|s| fraction(s.level))
            },
            agl: (altitude > 0.0 && altitude < f32::MAX).then_some(altitude as f64),
            airborne: !flight_state.is_landed && flight_state.gear == 1,
            vsi: (vsi.abs() < f32::MAX).then_some(vsi as f64),
            boost: instruments.boost.and_then(|b| fraction(b.reserves)),
        }
    }
}
pub fn decode(raw: &[u8]) -> Result<Frame, prost::DecodeError> {
    WireFrame::decode(raw).map(Into::into)
}
