import QtQuick
import QtQuick.Shapes
import Yasb.Bar
import "../widgets/FrameWelcome"

// One layout for the four bars of a frame around the screen: the left bar holds the widgets, the top, right and
// bottom bars are thin borders. The left and right bars draw the rounded inner corners past their own edge, so
// frameWidth must match the thickness of the top and bottom bars in config.yaml.
// A widget that declares `property Component popout` shows it in the bar's shared panel (Popout.qml), drawn in
// this bar's color, so keep the color opaque and backdrop off.
Bar {
    id: frame

    property real frameWidth: 10
    property real cornerRadius: 18
    // 0 is a plain circular corner; 1 is a fully eased corner, like a squircle, that blends into the edges
    property real smoothing: 1
    // How far the corner's base sits inside the border bars. At fractional display scaling (125%, 150%) each bar
    // window snaps to whole pixels, so without this a thin ledge shows where the curve meets the border.
    property real tuck: 1

    // Length of the curve along each edge. Smoothing stretches it past the radius so the curve has room to ease.
    readonly property real cornerSpan: cornerRadius * (1 + 0.5 * smoothing)

    // How far the window reaches past the bar's inner edge for the corners
    readonly property real edgeRadius: vertical ? frameWidth + cornerSpan : 0

    // YASB's right-click menu with Material Symbols icons
    contextMenu: Component {
        FrameMenu {}
    }

    property Popout popout: Popout {
        bar: frame
    }

    // The widget with a popout at a point in the window, or null. A widget can list `popoutParts`, items with a popout
    // of their own, such as each icon of a group; the panel then shows the part under the pointer, beside it
    function popoutWidgetAt(position: point): Item {
        for (const slot of slots) {
            // A slot can lose its contents while the bar reloads
            for (const loader of slot?.content?.children ?? []) {
                const item = (loader as Loader)?.item as Item
                if (!item || !loader.visible || !loader.contains(loader.mapFromItem(null, position)))
                    continue
                const parts = item.popoutParts ?? []
                for (let i = 0; i < parts.length; i++) {
                    const part = parts[i]
                    if (part && part.visible && part.popout && part.contains(part.mapFromItem(null, position)))
                        return part
                }
                if (item.popout)
                    return item
            }
        }
        return null
    }

    // The top and bottom corners on the bar's inner side, each with the strip it shares with the border.
    // The curve is a cubic Bézier. Its control points sit at c = 0.5523 for a circle, and further along the edges
    // as smoothing grows, which lowers the curvature where it meets the straight edges.
    function corners(): string {
        const t = frameWidth - tuck, reach = edgeRadius, span = cornerSpan, h = height
        const c = 0.5523 + 0.25 * smoothing
        const ease = span * (1 - c)
        const overlap = 1
        const left = edge === "left"
        const x = left ? width : 0
        const s = left ? 1 : -1
        const hidden = x - s * overlap
        return `M ${hidden} 0 L ${x + s * reach} 0 L ${x + s * reach} ${t} L ${x + s * span} ${t} `
            + `C ${x + s * ease} ${t} ${x} ${t + ease} ${x} ${t + span} L ${hidden} ${t + span} Z `
            + `M ${hidden} ${h} L ${x + s * reach} ${h} L ${x + s * reach} ${h - t} L ${x + s * span} ${h - t} `
            + `C ${x + s * ease} ${h - t} ${x} ${h - t - ease} ${x} ${h - t - span} L ${hidden} ${h - t - span} Z`
    }

    color: theme.colors.background
    radius: 0
    padding: 12
    spacing: 14

    Component.onDestruction: popout.hide()

    // Empty while the theme's fonts install on the first start
    Binding { target: frame.leftSlot; property: "visible"; value: !Welcome.installingFonts }
    Binding { target: frame.centerSlot; property: "visible"; value: !Welcome.installingFonts }
    Binding { target: frame.rightSlot; property: "visible"; value: !Welcome.installingFonts }

    // Where the pointer is along this bar, in screen coordinates, or NaN while it's off the bar. A panel grown out of
    // the bar stays open while the pointer is on the bar beside it, not only on the stretch that opened it, since
    // nothing shows where that stretch ends
    property real pointerAlong: NaN
    // The panel of this bar opened last: only it is held open by the bar beside it, so a long panel reaching past
    // another panel's stretch lets go when that one opens
    property QtObject lastOpened: null

    HoverHandler {
        onPointChanged: {
            frame.popout.hoveredWidget = hovered ? frame.popoutWidgetAt(point.scenePosition) : null
            const position = frame.mapToGlobal(point.position.x, point.position.y)
            frame.pointerAlong = hovered ? (frame.vertical ? position.y : position.x) : NaN
        }
        onHoveredChanged: {
            if (!hovered) {
                frame.popout.hoveredWidget = null
                frame.pointerAlong = NaN
            }
        }
    }

    Shape {
        parent: frame
        anchors.fill: parent
        visible: frame.vertical
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            fillColor: frame.color
            strokeWidth: -1

            PathSvg {
                path: frame.corners()
            }
        }
    }
}
