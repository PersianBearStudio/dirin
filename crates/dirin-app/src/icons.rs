use iced::widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Dashboard,
    Hosting,
    Join,
    People,
    Messenger,
    Diagnostics,
    Settings,
    Info,
    Refresh,
    Sun,
    Moon,
    Copy,
    Check,
    Warning,
    Close,
    Play,
    Stop,
    External,
    Trash,
    Plus,
    Shield,
    Router,
    Lock,
    Wifi,
    Globe,
    ChevronDown,
    Logo,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub kind: IconKind,
    pub color: Color,
    pub size: f32,
    pub stroke: f32,
}

pub fn icon(kind: IconKind, color: Color, size: f32) -> Element<'static, crate::Message> {
    canvas::Canvas::new(Icon {
        kind,
        color,
        size,
        stroke: 1.8,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

pub fn logo(color: Color, accent: Color, size: f32) -> Element<'static, crate::Message> {
    canvas::Canvas::new(Logo { color, accent })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct Logo {
    color: Color,
    accent: Color,
}

impl<Message> canvas::Program<Message> for Logo {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = bounds.width.min(bounds.height) / 24.0;
        let path = Path::new(|b| {
            b.rounded_rectangle(
                Point::new(1.0 * s, 1.0 * s),
                iced::Size::new(22.0 * s, 22.0 * s),
                (7.0 * s).into(),
            );
        });
        frame.fill(&path, self.accent);
        let stroke = Stroke {
            style: canvas::Style::Solid(self.color),
            width: 1.8 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let waves = Path::new(|b| {
            b.move_to(Point::new(5.5 * s, 9.0 * s));
            b.bezier_curve_to(
                Point::new(8.5 * s, 6.0 * s),
                Point::new(10.5 * s, 12.0 * s),
                Point::new(13.5 * s, 9.0 * s),
            );
            b.bezier_curve_to(
                Point::new(15.5 * s, 7.0 * s),
                Point::new(17.0 * s, 10.0 * s),
                Point::new(18.5 * s, 9.0 * s),
            );
            b.move_to(Point::new(5.5 * s, 13.5 * s));
            b.bezier_curve_to(
                Point::new(8.5 * s, 10.5 * s),
                Point::new(10.5 * s, 16.5 * s),
                Point::new(13.5 * s, 13.5 * s),
            );
            b.bezier_curve_to(
                Point::new(15.5 * s, 11.5 * s),
                Point::new(17.0 * s, 14.5 * s),
                Point::new(18.5 * s, 13.5 * s),
            );
            b.move_to(Point::new(5.5 * s, 18.0 * s));
            b.bezier_curve_to(
                Point::new(8.5 * s, 15.0 * s),
                Point::new(10.5 * s, 21.0 * s),
                Point::new(13.5 * s, 18.0 * s),
            );
            b.bezier_curve_to(
                Point::new(15.5 * s, 16.0 * s),
                Point::new(17.0 * s, 19.0 * s),
                Point::new(18.5 * s, 18.0 * s),
            );
        });
        frame.stroke(&waves, stroke);
        vec![frame.into_geometry()]
    }
}

impl<Message> canvas::Program<Message> for Icon {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = bounds.width.min(bounds.height) / 24.0;
        let p = |x: f32, y: f32| Point::new(x * s, y * s);
        let stroke = Stroke {
            style: canvas::Style::Solid(self.color),
            width: self.stroke * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let fill = self.color;
        let rounded = |frame: &mut Frame, x: f32, y: f32, w: f32, h: f32, r: f32| {
            let path = Path::new(|b| {
                b.rounded_rectangle(p(x, y), iced::Size::new(w * s, h * s), (r * s).into());
            });
            frame.fill(&path, fill);
        };
        let rounded_stroke = |frame: &mut Frame, x: f32, y: f32, w: f32, h: f32, r: f32| {
            let path = Path::new(|b| {
                b.rounded_rectangle(p(x, y), iced::Size::new(w * s, h * s), (r * s).into());
            });
            frame.stroke(&path, stroke);
        };
        let line = |frame: &mut Frame, x1: f32, y1: f32, x2: f32, y2: f32| {
            let path = Path::new(|b| {
                b.move_to(p(x1, y1));
                b.line_to(p(x2, y2));
            });
            frame.stroke(&path, stroke);
        };
        match self.kind {
            IconKind::Logo => {
                rounded_stroke(&mut frame, 2.0, 2.0, 20.0, 20.0, 6.0);
                line(&mut frame, 6.0, 9.0, 18.0, 9.0);
                line(&mut frame, 6.0, 14.0, 18.0, 14.0);
            }
            IconKind::Dashboard => {
                rounded(&mut frame, 3.0, 3.0, 7.5, 7.5, 2.0);
                rounded(&mut frame, 13.5, 3.0, 7.5, 7.5, 2.0);
                rounded(&mut frame, 3.0, 13.5, 7.5, 7.5, 2.0);
                rounded(&mut frame, 13.5, 13.5, 7.5, 7.5, 2.0);
            }
            IconKind::Hosting => {
                rounded_stroke(&mut frame, 3.0, 4.0, 18.0, 6.5, 2.0);
                rounded_stroke(&mut frame, 3.0, 13.5, 18.0, 6.5, 2.0);
                rounded(&mut frame, 6.0, 6.3, 1.8, 1.8, 0.9);
                rounded(&mut frame, 6.0, 15.8, 1.8, 1.8, 0.9);
                line(&mut frame, 10.5, 7.2, 17.5, 7.2);
                line(&mut frame, 10.5, 16.7, 17.5, 16.7);
            }
            IconKind::Join => {
                rounded_stroke(&mut frame, 4.0, 4.0, 16.0, 16.0, 4.0);
                line(&mut frame, 12.0, 8.0, 12.0, 16.0);
                let path = Path::new(|b| {
                    b.move_to(p(9.0, 13.0));
                    b.line_to(p(12.0, 16.0));
                    b.line_to(p(15.0, 13.0));
                });
                frame.stroke(&path, stroke);
            }
            IconKind::People => {
                let head = Path::new(|b| b.circle(p(9.0, 8.0), 3.2 * s));
                frame.stroke(&head, stroke);
                let head2 = Path::new(|b| b.circle(p(16.5, 9.5), 2.4 * s));
                frame.stroke(&head2, stroke);
                let body = Path::new(|b| {
                    b.move_to(p(3.5, 19.0));
                    b.bezier_curve_to(p(4.0, 14.0), p(6.5, 12.5), p(9.0, 12.5));
                    b.bezier_curve_to(p(11.5, 12.5), p(14.0, 14.0), p(14.5, 19.0));
                });
                frame.stroke(&body, stroke);
                let body2 = Path::new(|b| {
                    b.move_to(p(15.5, 14.0));
                    b.bezier_curve_to(p(18.5, 13.8), p(20.0, 15.5), p(20.5, 18.5));
                });
                frame.stroke(&body2, stroke);
            }
            IconKind::Messenger => {
                rounded_stroke(&mut frame, 3.0, 4.0, 18.0, 13.0, 4.0);
                let tail = Path::new(|b| {
                    b.move_to(p(8.0, 17.0));
                    b.line_to(p(6.5, 20.5));
                    b.line_to(p(11.5, 17.0));
                });
                frame.stroke(&tail, stroke);
                rounded(&mut frame, 7.0, 9.5, 1.8, 1.8, 0.9);
                rounded(&mut frame, 11.1, 9.5, 1.8, 1.8, 0.9);
                rounded(&mut frame, 15.2, 9.5, 1.8, 1.8, 0.9);
            }
            IconKind::Diagnostics => {
                let circle = Path::new(|b| b.circle(p(10.5, 10.5), 6.5 * s));
                frame.stroke(&circle, stroke);
                line(&mut frame, 15.5, 15.5, 20.5, 20.5);
                let pulse = Path::new(|b| {
                    b.move_to(p(7.0, 11.0));
                    b.line_to(p(9.0, 11.0));
                    b.line_to(p(10.3, 8.5));
                    b.line_to(p(11.8, 13.3));
                    b.line_to(p(13.0, 11.0));
                    b.line_to(p(14.5, 11.0));
                });
                frame.stroke(&pulse, stroke);
            }
            IconKind::Settings => {
                let inner = Path::new(|b| b.circle(p(12.0, 12.0), 3.0 * s));
                frame.stroke(&inner, stroke);
                let outer = Path::new(|b| b.circle(p(12.0, 12.0), 7.0 * s));
                frame.stroke(&outer, stroke);
                for (dx, dy) in [
                    (0.0, -1.0),
                    (0.0, 1.0),
                    (-1.0, 0.0),
                    (1.0, 0.0),
                    (0.707, 0.707),
                    (-0.707, 0.707),
                    (0.707, -0.707),
                    (-0.707, -0.707),
                ] {
                    line(
                        &mut frame,
                        12.0 + dx * 7.0,
                        12.0 + dy * 7.0,
                        12.0 + dx * 9.5,
                        12.0 + dy * 9.5,
                    );
                }
            }
            IconKind::Info => {
                let circle = Path::new(|b| b.circle(p(12.0, 12.0), 9.0 * s));
                frame.stroke(&circle, stroke);
                line(&mut frame, 12.0, 11.0, 12.0, 16.5);
                rounded(&mut frame, 11.1, 7.0, 1.8, 1.8, 0.9);
            }
            IconKind::Refresh => {
                let path = Path::new(|b| b.circle(p(12.0, 12.0), 7.5 * s));
                frame.stroke(&path, stroke);
                let arrow = Path::new(|b| {
                    b.move_to(p(14.5, 2.8));
                    b.line_to(p(18.2, 5.0));
                    b.line_to(p(14.0, 6.8));
                });
                frame.stroke(&arrow, stroke);
            }
            IconKind::Sun => {
                let circle = Path::new(|b| b.circle(p(12.0, 12.0), 4.0 * s));
                frame.stroke(&circle, stroke);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::PI / 4.0;
                    let (sin, cos) = a.sin_cos();
                    line(
                        &mut frame,
                        12.0 + cos * 6.5,
                        12.0 + sin * 6.5,
                        12.0 + cos * 9.0,
                        12.0 + sin * 9.0,
                    );
                }
            }
            IconKind::Moon => {
                let path = Path::new(|b| {
                    b.move_to(p(15.0, 4.0));
                    b.bezier_curve_to(p(7.0, 5.5), p(5.5, 15.0), p(13.0, 19.5));
                    b.bezier_curve_to(p(15.0, 20.3), p(17.0, 20.0), p(18.5, 19.0));
                    b.bezier_curve_to(p(12.5, 17.5), p(10.0, 10.0), p(15.0, 4.0));
                });
                frame.stroke(&path, stroke);
            }
            IconKind::Copy => {
                rounded_stroke(&mut frame, 8.0, 8.0, 12.0, 12.0, 2.5);
                let back = Path::new(|b| {
                    b.move_to(p(6.0, 15.0));
                    b.line_to(p(4.5, 15.0));
                    b.bezier_curve_to(p(3.5, 15.0), p(3.5, 14.5), p(3.5, 13.5));
                    b.line_to(p(3.5, 6.0));
                    b.bezier_curve_to(p(3.5, 4.5), p(4.5, 4.0), p(6.0, 4.0));
                    b.line_to(p(13.0, 4.0));
                    b.bezier_curve_to(p(15.0, 4.0), p(15.0, 5.0), p(15.0, 6.5));
                });
                frame.stroke(&back, stroke);
            }
            IconKind::Check => {
                let path = Path::new(|b| {
                    b.move_to(p(4.5, 12.5));
                    b.line_to(p(9.5, 17.5));
                    b.line_to(p(19.5, 6.5));
                });
                frame.stroke(&path, stroke);
            }
            IconKind::Warning => {
                let path = Path::new(|b| {
                    b.move_to(p(12.0, 3.5));
                    b.line_to(p(21.0, 19.5));
                    b.line_to(p(3.0, 19.5));
                    b.close();
                });
                frame.stroke(&path, stroke);
                line(&mut frame, 12.0, 9.0, 12.0, 14.0);
                rounded(&mut frame, 11.1, 16.0, 1.8, 1.8, 0.9);
            }
            IconKind::Close => {
                line(&mut frame, 5.5, 5.5, 18.5, 18.5);
                line(&mut frame, 18.5, 5.5, 5.5, 18.5);
            }
            IconKind::Play => {
                let path = Path::new(|b| {
                    b.move_to(p(8.0, 5.0));
                    b.line_to(p(19.0, 12.0));
                    b.line_to(p(8.0, 19.0));
                    b.close();
                });
                frame.fill(&path, fill);
            }
            IconKind::Stop => {
                rounded(&mut frame, 6.0, 6.0, 12.0, 12.0, 2.0);
            }
            IconKind::External => {
                rounded_stroke(&mut frame, 4.0, 7.0, 13.0, 13.0, 3.0);
                line(&mut frame, 11.0, 13.0, 20.0, 4.0);
                let path = Path::new(|b| {
                    b.move_to(p(14.0, 4.0));
                    b.line_to(p(20.0, 4.0));
                    b.line_to(p(20.0, 10.0));
                });
                frame.stroke(&path, stroke);
            }
            IconKind::Trash => {
                line(&mut frame, 4.0, 7.0, 20.0, 7.0);
                let lid = Path::new(|b| {
                    b.move_to(p(9.0, 7.0));
                    b.line_to(p(9.0, 4.5));
                    b.line_to(p(15.0, 4.5));
                    b.line_to(p(15.0, 7.0));
                });
                frame.stroke(&lid, stroke);
                rounded_stroke(&mut frame, 6.0, 7.0, 12.0, 13.0, 2.0);
                line(&mut frame, 10.0, 11.0, 10.0, 16.0);
                line(&mut frame, 14.0, 11.0, 14.0, 16.0);
            }
            IconKind::Plus => {
                line(&mut frame, 12.0, 5.0, 12.0, 19.0);
                line(&mut frame, 5.0, 12.0, 19.0, 12.0);
            }
            IconKind::Shield => {
                let path = Path::new(|b| {
                    b.move_to(p(12.0, 3.0));
                    b.line_to(p(19.5, 6.0));
                    b.line_to(p(19.5, 11.5));
                    b.bezier_curve_to(p(19.5, 16.0), p(16.0, 19.5), p(12.0, 21.0));
                    b.bezier_curve_to(p(8.0, 19.5), p(4.5, 16.0), p(4.5, 11.5));
                    b.line_to(p(4.5, 6.0));
                    b.close();
                });
                frame.stroke(&path, stroke);
                let check = Path::new(|b| {
                    b.move_to(p(8.5, 12.0));
                    b.line_to(p(11.0, 14.5));
                    b.line_to(p(15.5, 9.5));
                });
                frame.stroke(&check, stroke);
            }
            IconKind::Router => {
                rounded_stroke(&mut frame, 3.0, 12.0, 18.0, 8.0, 3.0);
                rounded(&mut frame, 6.5, 15.0, 2.0, 2.0, 1.0);
                rounded(&mut frame, 10.5, 15.0, 2.0, 2.0, 1.0);
                line(&mut frame, 14.0, 16.0, 18.0, 16.0);
                line(&mut frame, 8.0, 12.0, 6.0, 6.0);
                line(&mut frame, 16.0, 12.0, 18.0, 6.0);
            }
            IconKind::Lock => {
                rounded_stroke(&mut frame, 5.0, 10.5, 14.0, 10.0, 2.5);
                let shackle = Path::new(|b| {
                    b.move_to(p(8.0, 10.5));
                    b.line_to(p(8.0, 7.5));
                    b.bezier_curve_to(p(8.0, 3.0), p(16.0, 3.0), p(16.0, 7.5));
                    b.line_to(p(16.0, 10.5));
                });
                frame.stroke(&shackle, stroke);
                rounded(&mut frame, 11.1, 13.5, 1.8, 3.5, 0.9);
            }
            IconKind::Wifi => {
                for r in [4.0f32, 8.0, 12.0] {
                    let path = Path::new(|b| {
                        let cy = 17.0;
                        b.move_to(p(12.0 - r, cy));
                        b.bezier_curve_to(
                            p(12.0 - r, cy - r * 0.7),
                            p(12.0 - r * 0.55, cy - r),
                            p(12.0, cy - r),
                        );
                        b.bezier_curve_to(
                            p(12.0 + r * 0.55, cy - r),
                            p(12.0 + r, cy - r * 0.7),
                            p(12.0 + r, cy),
                        );
                    });
                    frame.stroke(&path, stroke);
                }
                rounded(&mut frame, 11.0, 16.0, 2.0, 2.0, 1.0);
            }
            IconKind::Globe => {
                let circle = Path::new(|b| b.circle(p(12.0, 12.0), 9.0 * s));
                frame.stroke(&circle, stroke);
                let ellipse = Path::new(|b| {
                    b.move_to(p(12.0, 3.0));
                    b.bezier_curve_to(p(7.5, 5.0), p(7.5, 19.0), p(12.0, 21.0));
                    b.bezier_curve_to(p(16.5, 19.0), p(16.5, 5.0), p(12.0, 3.0));
                });
                frame.stroke(&ellipse, stroke);
                line(&mut frame, 3.0, 12.0, 21.0, 12.0);
                line(&mut frame, 5.0, 7.0, 19.0, 7.0);
                line(&mut frame, 5.0, 17.0, 19.0, 17.0);
            }
            IconKind::ChevronDown => {
                let path = Path::new(|b| {
                    b.move_to(p(6.0, 9.0));
                    b.line_to(p(12.0, 15.0));
                    b.line_to(p(18.0, 9.0));
                });
                frame.stroke(&path, stroke);
            }
        }
        vec![frame.into_geometry()]
    }
}
