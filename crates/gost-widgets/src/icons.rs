//! Generic icons shared by demo apps and tests.

use std::sync::OnceLock;

use gost_core::{IconData, IconDef, IconShapeDef, Point, ShapeSource, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum IconKind {
    Grid,
    Chevron,
    Download,
    Upload,
    Ping,
    Arrow,
    Import,
    Search,
    Briefcase,
    Shield,
    LockSmall,
    ShieldCheck,
    Lock,
    LockTiny,
    GridNav,
    Settings,
    Close,
    Qr,
    Link,
    File,
    Check,
    LockAdmin,
    CloseSmall,
    Eye,
    LogoK,
    Power,
}

pub const ALL: [IconKind; 26] = [
    IconKind::Grid,
    IconKind::Chevron,
    IconKind::Download,
    IconKind::Upload,
    IconKind::Ping,
    IconKind::Arrow,
    IconKind::Import,
    IconKind::Search,
    IconKind::Briefcase,
    IconKind::Shield,
    IconKind::LockSmall,
    IconKind::ShieldCheck,
    IconKind::Lock,
    IconKind::LockTiny,
    IconKind::GridNav,
    IconKind::Settings,
    IconKind::Close,
    IconKind::Qr,
    IconKind::Link,
    IconKind::File,
    IconKind::Check,
    IconKind::LockAdmin,
    IconKind::CloseSmall,
    IconKind::Eye,
    IconKind::LogoK,
    IconKind::Power,
];

static ICON_DATA: OnceLock<Vec<IconData>> = OnceLock::new();

/// Parsed icon geometry, cached once per process (was re-parsed every frame).
pub fn data(kind: IconKind) -> &'static IconData {
    let cache = ICON_DATA.get_or_init(|| ALL.iter().map(|kind| def(*kind).build()).collect());
    &cache[kind as usize]
}

pub fn def(kind: IconKind) -> &'static IconDef {
    match kind {
        IconKind::Grid => &ICON_GRID,
        IconKind::Chevron => &ICON_CHEVRON,
        IconKind::Download => &ICON_DOWNLOAD,
        IconKind::Upload => &ICON_UPLOAD,
        IconKind::Ping => &ICON_PING,
        IconKind::Arrow => &ICON_ARROW,
        IconKind::Import => &ICON_IMPORT,
        IconKind::Search => &ICON_SEARCH,
        IconKind::Briefcase => &ICON_BRIEFCASE,
        IconKind::Shield => &ICON_SHIELD,
        IconKind::LockSmall => &ICON_LOCKSMALL,
        IconKind::ShieldCheck => &ICON_SHIELDCHECK,
        IconKind::Lock => &ICON_LOCK,
        IconKind::LockTiny => &ICON_LOCKTINY,
        IconKind::GridNav => &ICON_GRIDNAV,
        IconKind::Settings => &ICON_SETTINGS,
        IconKind::Close => &ICON_CLOSE,
        IconKind::Qr => &ICON_QR,
        IconKind::Link => &ICON_LINK,
        IconKind::File => &ICON_FILE,
        IconKind::Check => &ICON_CHECK,
        IconKind::LockAdmin => &ICON_LOCKADMIN,
        IconKind::CloseSmall => &ICON_CLOSESMALL,
        IconKind::Eye => &ICON_EYE,
        IconKind::LogoK => &ICON_LOGOK,
        IconKind::Power => &ICON_POWER,
    }
}

static ICON_GRID: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 18.0,
    height: 18.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M3 3h6v6H3zM11 3h6v6h-6zM3 11h6v6H3zM11 11h6v6h-6z"),
        fill: false,
        stroke: Some(1.6),
    }],
};
static ICON_CHEVRON: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 7.0,
    height: 12.0,
    view_box: Size::new(7.0, 12.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M1 1l4.667 5L1 11"),
        fill: false,
        stroke: Some(1.7),
    }],
};
static ICON_DOWNLOAD: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 12.0,
    height: 15.0,
    view_box: Size::new(10.0, 13.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M5 1v10M1 7.375L5 11.333 9 7.375"),
        fill: false,
        stroke: Some(1.7),
    }],
};
static ICON_UPLOAD: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 12.0,
    height: 15.0,
    view_box: Size::new(10.0, 13.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M5 12V2M1 5.958L5 2l4 3.958"),
        fill: false,
        stroke: Some(1.7),
    }],
};
static ICON_PING: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 14.0,
    height: 14.0,
    view_box: Size::new(16.0, 16.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path("M2 8a6 6 0 0 1 12 0M10.5 3.5L14 8l-4.5 1"),
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M14 8a6 6 0 0 1-12 0"),
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Circle {
                center: Point::new(8.0, 8.0),
                radius: 1.2,
            },
            fill: true,
            stroke: None,
        },
    ],
};
static ICON_ARROW: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 14.0,
    height: 10.0,
    view_box: Size::new(14.0, 10.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M1 5h11M8.5 1.5L12 5l-3.5 3.5"),
        fill: false,
        stroke: Some(1.5),
    }],
};
static ICON_IMPORT: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 15.0,
    height: 15.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path("M12 3v12"),
            fill: false,
            stroke: Some(2.0),
        },
        IconShapeDef {
            source: ShapeSource::Path("m7 10 5 5 5-5"),
            fill: false,
            stroke: Some(2.0),
        },
        IconShapeDef {
            source: ShapeSource::Path("M5 21h14"),
            fill: false,
            stroke: Some(2.0),
        },
    ],
};
static ICON_SEARCH: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 16.0,
    height: 16.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Circle {
                center: Point::new(11.0, 11.0),
                radius: 7.0,
            },
            fill: false,
            stroke: Some(1.8),
        },
        IconShapeDef {
            source: ShapeSource::Path("m20 20-3.8-3.8"),
            fill: false,
            stroke: Some(1.8),
        },
    ],
};
static ICON_BRIEFCASE: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 18.0,
    height: 18.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 2.5,
                y: 6.5,
                width: 15.0,
                height: 10.0,
                radius: 2.0,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M7 6.5V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1.5"),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_SHIELD: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 18.0,
    height: 18.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M10 2.5 16.5 5v4.5c0 4-2.7 7-6.5 8-3.8-1-6.5-4-6.5-8V5L10 2.5z"),
        fill: false,
        stroke: Some(1.6),
    }],
};
static ICON_LOCKSMALL: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 15.0,
    height: 15.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 4.5,
                y: 10.5,
                width: 15.0,
                height: 10.0,
                radius: 2.5,
            },
            fill: false,
            stroke: Some(1.7),
        },
        IconShapeDef {
            source: ShapeSource::Path("M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3"),
            fill: false,
            stroke: Some(1.7),
        },
    ],
};
static ICON_SHIELDCHECK: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 19.0,
    height: 19.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path("M12 3l7 3v5c0 4.5-3 8.5-7 10-4-1.5-7-5.5-7-10V6l7-3z"),
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M9.5 12l2 2 3.5-4"),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_LOCK: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 19.0,
    height: 19.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 4.5,
                y: 10.5,
                width: 15.0,
                height: 10.0,
                radius: 2.5,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3"),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_LOCKTINY: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 15.0,
    height: 15.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 4.5,
                y: 10.5,
                width: 15.0,
                height: 10.0,
                radius: 2.5,
            },
            fill: false,
            stroke: Some(1.7),
        },
        IconShapeDef {
            source: ShapeSource::Path("M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3"),
            fill: false,
            stroke: Some(1.7),
        },
    ],
};
static ICON_GRIDNAV: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 22.0,
    height: 22.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M3 3h6v6H3zM11 3h6v6h-6zM3 11h6v6H3zM11 11h6v6h-6z"),
        fill: false,
        stroke: Some(1.6),
    }],
};
static ICON_SETTINGS: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 22.0,
    height: 22.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path(
            "M4 7a2 2 0 0 1 2-2h12a2 2 0 1 1 0 4 2 2 0 0 0-2 2v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7z",
        ),
        fill: false,
        stroke: Some(1.6),
    }],
};
static ICON_CLOSE: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 12.0,
    height: 12.0,
    view_box: Size::new(12.0, 12.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M2 2l8 8M10 2l-8 8"),
        fill: false,
        stroke: Some(1.8),
    }],
};
static ICON_QR: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 20.0,
    height: 20.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 1.5,
                y: 1.5,
                width: 5.4,
                height: 5.4,
                radius: 1.2,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 13.1,
                y: 1.5,
                width: 5.4,
                height: 5.4,
                radius: 1.2,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 1.5,
                y: 13.1,
                width: 5.4,
                height: 5.4,
                radius: 1.2,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path(
                "M13.1 13.1h2.9v2.9h-2.9zM17 17h1.5M12 12h1.6M10 1.5v3M1.5 11h2.8M12 10h3",
            ),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_LINK: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 20.0,
    height: 20.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 4.0,
                y: 5.5,
                width: 11.0,
                height: 13.0,
                radius: 2.0,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 6.5,
                y: 2.5,
                width: 11.0,
                height: 13.0,
                radius: 2.0,
            },
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M9 10h6M9 13.5h4"),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_FILE: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 20.0,
    height: 20.0,
    view_box: Size::new(20.0, 20.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path(
                "M11.5 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7l-4.5-4.5z",
            ),
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Path("M11.5 2.5V7H16"),
            fill: false,
            stroke: Some(1.6),
        },
    ],
};
static ICON_CHECK: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 10.0,
    height: 8.0,
    view_box: Size::new(10.0, 8.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M1 4l2.7 2.7L9 1"),
        fill: false,
        stroke: Some(1.7),
    }],
};
static ICON_LOCKADMIN: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 21.0,
    height: 21.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Rect {
                x: 4.5,
                y: 10.5,
                width: 15.0,
                height: 10.0,
                radius: 2.5,
            },
            fill: false,
            stroke: Some(1.7),
        },
        IconShapeDef {
            source: ShapeSource::Path("M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3"),
            fill: false,
            stroke: Some(1.7),
        },
    ],
};
static ICON_CLOSESMALL: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 12.0,
    height: 12.0,
    view_box: Size::new(12.0, 12.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path("M2 2l8 8M10 2l-8 8"),
        fill: false,
        stroke: Some(1.8),
    }],
};
static ICON_EYE: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 17.0,
    height: 12.0,
    view_box: Size::new(20.0, 14.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path(
                "M1.5 7S4.5 1.8 10 1.8 18.5 7 18.5 7 15.5 12.2 10 12.2 1.5 7 1.5 7Z",
            ),
            fill: false,
            stroke: Some(1.6),
        },
        IconShapeDef {
            source: ShapeSource::Circle {
                center: Point::new(10.0, 7.0),
                radius: 2.6,
            },
            fill: false,
            stroke: Some(1.6),
        },
    ],
};

static ICON_LOGOK: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 24.0,
    height: 24.0,
    view_box: Size::new(180.0, 180.0),
    shapes: &[IconShapeDef {
        source: ShapeSource::Path(
            "M54.4778 47.7122H81.5224C85.4562 47.7122 87.423 49.679 87.423 53.6128V66.3975H73.1632C70.5407 66.3975 69.2294 67.7087 69.2294 70.3313V82.1325L107.584 50.6625C109.878 48.6956 112.501 47.7122 115.451 47.7122H127.744C132.006 47.7122 132.661 49.5151 129.711 53.1211L93.3237 86.558C91.029 88.5249 91.029 90.6557 93.3237 92.9504L130.203 125.896C133.809 130.157 132.989 132.288 127.744 132.288H114.959C112.665 132.288 110.534 131.304 108.567 129.338L69.2294 95.9007V125.404C69.2294 129.993 66.9347 132.288 62.3453 132.288H54.4778C49.8884 132.288 47.5938 129.993 47.5938 125.404V54.5962C47.5938 50.0068 49.8884 47.7122 54.4778 47.7122Z",
        ),
        fill: true,
        stroke: None,
    }],
};

static ICON_POWER: IconDef = IconDef {
    cache: std::sync::OnceLock::new(),
    width: 24.0,
    height: 24.0,
    view_box: Size::new(24.0, 24.0),
    shapes: &[
        IconShapeDef {
            source: ShapeSource::Path("M18.36 5.64A9 9 0 1 1 5.64 5.64"),
            fill: false,
            stroke: Some(1.8),
        },
        IconShapeDef {
            source: ShapeSource::Path("M12 3v9"),
            fill: false,
            stroke: Some(1.8),
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_proto_icon_builds() {
        for kind in [
            IconKind::Grid,
            IconKind::Chevron,
            IconKind::Download,
            IconKind::Upload,
            IconKind::Ping,
            IconKind::Arrow,
            IconKind::Import,
            IconKind::Search,
            IconKind::Briefcase,
            IconKind::Shield,
            IconKind::LockSmall,
            IconKind::ShieldCheck,
            IconKind::Lock,
            IconKind::LockTiny,
            IconKind::GridNav,
            IconKind::Settings,
            IconKind::Close,
            IconKind::Qr,
            IconKind::Link,
            IconKind::File,
            IconKind::Check,
            IconKind::LockAdmin,
            IconKind::CloseSmall,
            IconKind::Eye,
            IconKind::LogoK,
        ] {
            let data = def(kind).build();
            assert!(!data.shapes.is_empty(), "{kind:?} has no shapes");
            assert!(
                data.shapes
                    .iter()
                    .all(|shape| !shape.path.commands.is_empty()),
                "{kind:?} has an empty path"
            );
        }
    }
}
