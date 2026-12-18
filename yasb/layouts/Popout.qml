import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import Yasb.Common
import Yasb.Bar

// One panel for a whole bar, shared by every widget that declares `property Component popout`. Hovering such a
// widget grows the panel out of the bar beside it with the contents sliding out from behind the bar; moving to
// another widget slides and resizes the panel to it while the old contents fade out and the new ones fade in, and a
// spring squashes and stretches it along its motion. Drawn in the bar's color, with curves into the bar's edge.
PopupWindow {
    id: popout

    required property BarBase bar
    // The curves where the panel meets the bar, the panel's outer corners, and the space around its contents
    property real fillet: 18
    property real cornerRadius: 24
    property real padding: 16
    // Growing, shrinking and moving overshoot a little; the contents fade in and out
    property int spatialDuration: 500
    property list<real> spatialCurve: [0.38, 1.21, 0.22, 1, 1, 1]
    property int fadeInDuration: 300
    property list<real> fadeInCurve: [0.34, 0.88, 0.34, 1, 1, 1]
    property int fadeOutDuration: 200
    property list<real> fadeOutCurve: [0.34, 0.8, 0.34, 1, 1, 1]
    // The squash and stretch while moving: a spring pulls the panel toward a stretch of 1 + speed * stretchScale
    // along its motion (at most 1 + maxStretch), squashed as much across it
    property real stiffness: 200
    property real damping: 16
    property real stretchScale: 0.000015
    property real maxStretch: 0.35
    // How long the panel stays after the pointer leaves the widget and the panel
    property int closeDelay: 80
    // How far past the panel's edge the pointer still counts as on it, in pixels
    property real hoverMargin: 16
    // Whether the pointer is on the panel: over its full size from the start, so a quick move off the bar lands on
    // it while it's still growing, and up to hoverMargin past its edge, so a hand resting on the edge can't make it
    // flicker
    property bool pointerOnPanel: false

    // The widget under the pointer that has a popout, set by the bar
    property Item hoveredWidget: null
    // The pointer on the bar beside the open panel, anywhere across the bar and up to hoverMargin past the panel's
    // ends: it stays open there, not only over the widget that opened it (see frame.qml's pointerAlong)
    readonly property bool barHolds: {
        const along = bar.pointerAlong
        if (!visible || exit.running || along === undefined || isNaN(along))
            return false
        const local = along - (vertical ? y : x)
        return local >= start - hoverMargin && local <= start + length + hoverMargin
    }
    onBarHoldsChanged: refresh()
    // The widget whose contents the panel shows
    property Item widget: null
    property real reveal: 0
    property bool frontIsA: true
    // The new contents fading in, the previous ones fading out, and all of them while opening or closing
    property real incoming: 1
    property real outgoing: 0
    property real contentsShown: 0
    // Space kept across the bar while the panel shows, so a deeper panel grows inside the same native window
    property real reserved: 0
    // Windows shows a window's last frame again when it reopens, so the empty frame is drawn before hiding
    property int framesUntilHidden: 0

    // The spring: scale along and across the bar, their velocities, and where the panel's center was last frame
    property real alongScale: 1
    property real acrossScale: 1
    property real alongVelocity: 0
    property real acrossVelocity: 0
    property point lastCenter
    property bool hasLastCenter: false
    property bool springActive: false

    readonly property string edge: bar.edge
    readonly property bool vertical: bar.vertical
    readonly property bool mirrored: edge === "right" || edge === "top"
    readonly property real barLength: vertical ? bar.height : bar.width
    readonly property Loader front: frontIsA ? loaderA : loaderB
    readonly property Loader back: frontIsA ? loaderB : loaderA
    readonly property Item frontItem: front.item as Item

    // The panel's size across and along the bar, and where it starts along the bar, for the front contents
    readonly property real targetDepth: frontItem ? (vertical ? frontItem.implicitWidth : frontItem.implicitHeight) + 2 * padding : 0
    readonly property real targetLength: frontItem ? (vertical ? frontItem.implicitHeight : frontItem.implicitWidth) + 2 * padding : 0
    // Where the panel was, for when its widget goes away, such as a taskbar icon whose last window closed
    property real keptStart: 0
    readonly property real targetStart: {
        if (!widget)
            return keptStart
        const origin = widget.mapToItem(bar, 0, 0)
        const center = vertical ? origin.y + widget.height / 2 : origin.x + widget.width / 2
        return Math.max(fillet, Math.min(center - targetLength / 2, barLength - targetLength - fillet))
    }

    property real depth: targetDepth
    property real length: targetLength
    property real start: targetStart

    onTargetStartChanged: if (widget) keptStart = targetStart
    // A widget destroyed while its panel shows: the panel closes where it is
    onWidgetChanged: if (!widget && visible) close()
    // The overshooting curve takes the reveal past 1 while opening and below 0 while closing
    readonly property real shownDepth: Math.max(0, depth * reveal)

    // Scales across the bar from the bar's edge, so the panel stays on it, and along the bar from the panel's center
    readonly property matrix4x4 deform: {
        const middle = start + length / 2
        const sx = vertical ? acrossScale : alongScale
        const sy = vertical ? alongScale : acrossScale
        const x0 = vertical ? (edge === "left" ? 0 : width) : middle
        const y0 = vertical ? middle : (edge === "top" ? 0 : height)
        return Qt.matrix4x4(sx, 0, 0, x0 * (1 - sx), 0, sy, 0, y0 * (1 - sy), 0, 0, 1, 0, 0, 0, 0, 1)
    }

    Behavior on depth {
        enabled: popout.visible
        NumberAnimation { duration: popout.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: popout.spatialCurve }
    }
    Behavior on length {
        enabled: popout.visible
        NumberAnimation { duration: popout.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: popout.spatialCurve }
    }
    Behavior on start {
        enabled: popout.visible
        NumberAnimation { duration: popout.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: popout.spatialCurve }
    }

    function refresh() {
        if (hoveredWidget)
            open(hoveredWidget)
        else if (pointerOnPanel || held || barHolds)
            closeTimer.stop()
        else if (visible)
            closeTimer.restart()
    }

    // Whether a point of the panel's window is on the panel at its full size, or within margin of it
    function onPanel(x: real, y: real, margin: real): bool {
        const along = vertical ? y : x
        const across = edge === "right" ? width - x : edge === "bottom" ? height - y : vertical ? x : y
        return along >= start - margin && along <= start + length + margin && across <= depth + margin
    }

    // Once it starts closing it finishes: the pointer coming back onto it doesn't grow it again
    function trackPointer(inWindow: bool, position: point) {
        const on = inWindow && !exit.running && onPanel(position.x, position.y, hoverMargin)
        if (on === pointerOnPanel)
            return
        pointerOnPanel = on
        refresh()
    }

    function open(target: Item) {
        closeTimer.stop()
        exit.stop()
        hideContents.stop()
        framesUntilHidden = 0
        if (!visible) {
            frontIsA = true
            loaderB.sourceComponent = null
            loaderA.sourceComponent = target.popout
            widget = target
            incoming = 1
            outgoing = 0
            reserved = reserveFor(targetDepth)
            place()
            show()
        } else if (target !== widget) {
            back.sourceComponent = target.popout
            frontIsA = !frontIsA
            widget = target
            reserved = Math.max(reserved, reserveFor(targetDepth))
            outgoing = incoming
            incoming = 0
            fadeIn.restart()
            fadeOut.restart()
        }
        if (reveal < 1 && !enter.running)
            enter.restart()
        if (contentsShown < 1 && !showContents.running)
            showContents.restart()

        // Keep ordinary hover popouts non-focusable. Widgets that expose
        // `takesFocus: true` can activate this shared window for text input.
        Qt.callLater(popout.syncInputFocus)
    }

    function syncInputFocus() {
        if (widget?.takesFocus && visible)
            requestActivate()
    }

    function close() {
        if (!visible || exit.running)
            return
        closeTimer.stop()
        enter.stop()
        showContents.stop()
        exit.restart()
        hideContents.restart()
    }

    function finishHiding() {
        hide()
        fadeIn.stop()
        fadeOut.stop()
        reveal = 0
        contentsShown = 0
        loaderA.sourceComponent = null
        loaderB.sourceComponent = null
        widget = null
        reserved = 0
        resetSpring()
    }

    // Room for the overshoot of the spatial curve and for the spring's stretch
    function reserveFor(target: real): real {
        return Math.ceil(target * 1.15)
    }

    // Across the bar the window keeps `reserved`, along it the bar's whole length, so the panel never moves or
    // resizes the native window while it animates
    function place() {
        const origin = bar.mapToGlobal(0, 0)
        const across = Math.ceil(reserved)
        if (vertical) {
            width = across
            height = Math.ceil(bar.height)
            x = edge === "left" ? Math.round(origin.x + bar.width) : Math.round(origin.x) - across
            y = Math.round(origin.y)
        } else {
            width = Math.ceil(bar.width)
            height = across
            x = Math.round(origin.x)
            y = edge === "top" ? Math.round(origin.y + bar.height) : Math.round(origin.y) - across
        }
    }

    function resetSpring() {
        alongScale = 1
        acrossScale = 1
        alongVelocity = 0
        acrossVelocity = 0
        hasLastCenter = false
        springActive = false
    }

    // The panel's velocity sets a target stretch along its motion and a squash across it, and an underdamped spring,
    // its damping integrated implicitly, follows that target
    function stepSpring(dt: real) {
        const center = Qt.point(start + length / 2, shownDepth / 2)
        if (!hasLastCenter) {
            lastCenter = center
            hasLastCenter = true
            return
        }
        const moved = Qt.point(center.x - lastCenter.x, center.y - lastCenter.y)
        lastCenter = center
        if (dt > 0.1 || dt < 0.001)
            return
        const vAlong = moved.x / dt
        const vAcross = moved.y / dt
        const speed = Math.hypot(vAlong, vAcross)
        if (!springActive) {
            if (speed < 5)
                return
            springActive = true
        }

        let alongTarget = 1
        let acrossTarget = 1
        if (speed > 5) {
            const stretch = 1 + Math.min(speed * stretchScale, maxStretch)
            const squash = 1 / stretch
            const cos2 = (vAlong / speed) ** 2
            const sin2 = (vAcross / speed) ** 2
            alongTarget = stretch * cos2 + squash * sin2
            acrossTarget = stretch * sin2 + squash * cos2
        }

        const invDamp = 1 / (1 + damping * dt)
        alongVelocity = (alongVelocity - stiffness * (alongScale - alongTarget) * dt) * invDamp
        acrossVelocity = (acrossVelocity - stiffness * (acrossScale - acrossTarget) * dt) * invDamp
        alongScale += alongVelocity * dt
        acrossScale += acrossVelocity * dt

        const epsilon = 0.002
        if (Math.abs(alongScale - 1) < epsilon && Math.abs(acrossScale - 1) < epsilon
                && Math.abs(alongVelocity) < epsilon && Math.abs(acrossVelocity) < epsilon && speed < 5) {
            alongScale = 1
            acrossScale = 1
            alongVelocity = 0
            acrossVelocity = 0
            springActive = false
        }
    }

    // Window coordinates of a point `along` the bar and `across` it, away from the bar
    function point(along: real, across: real): string {
        switch (edge) {
        case "right":
            return `${width - across} ${along}`
        case "top":
            return `${along} ${across}`
        case "bottom":
            return `${along} ${height - across}`
        default:
            return `${across} ${along}`
        }
    }

    function arc(radius: real, sweep: int, along: real, across: real): string {
        return `A ${radius} ${radius} 0 0 ${mirrored ? 1 - sweep : sweep} ${point(along, across)}`
    }

    // The panel with a curve into the bar at each end. Both curves keep their radius at any depth: while the panel
    // is shallower than the two together, the two arcs meet tangent to each other, so a shallow panel is a rounded
    // mound rising out of the bar
    function outline(): string {
        const d = shownDepth, s = start, l = length
        if (d <= 0 || l <= 0)
            return ""
        const f = fillet
        const c = Math.min(cornerRadius, l / 2)
        const reach = f + c
        // How far along the bar the curve into the bar starts before the corner's center
        const run = d >= reach ? reach : Math.sqrt(reach * reach - (reach - d) * (reach - d))
        // Where the two arcs meet, a fraction f / reach of the way from the curve's center to the corner's
        const meetAlong = run * f / reach
        const meetAcross = f + (d - c - f) * f / reach
        const first = s + c, last = s + l - c
        const path = [`M ${point(first - run, 0)}`]
        if (d >= reach)
            path.push(arc(f, 0, s, f), `L ${point(s, d - c)}`)
        else
            path.push(arc(f, 0, first - run + meetAlong, meetAcross))
        path.push(arc(c, 1, first, d), `L ${point(last, d)}`)
        if (d >= reach)
            path.push(arc(c, 1, s + l, d - c), `L ${point(s + l, f)}`)
        else
            path.push(arc(c, 1, last + run - meetAlong, meetAcross))
        path.push(arc(f, 0, last + run, 0), "Z")
        return path.join(" ")
    }

    // True while the widget shown asks to stay open, with `readonly property bool keepOpen` (the tray, while an
    // app's menu is showing)
    readonly property bool held: widget?.keepOpen === true

    onHoveredWidgetChanged: refresh()
    // Once the widget lets go, such as the tray after an app's menu or window took over, the panel closes as usual
    onHeldChanged: if (!held) refresh()
    onReservedChanged: {
        if (visible)
            place()
    }
    // Contents that grow while shown, such as a section opened inside them, take the window with them
    onTargetDepthChanged: {
        if (visible)
            reserved = Math.max(reserved, reserveFor(targetDepth))
    }
    onAfterAnimating: {
        if (framesUntilHidden === 0)
            return
        if (--framesUntilHidden === 0)
            finishHiding()
        else
            update()
    }

    // A window owned by the bar would be destroyed by Windows together with it, before QML cleans up
    transientParent: null
    flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.NoDropShadowWindowHint
        | (widget?.takesFocus ? 0 : Qt.WindowDoesNotAcceptFocus)
    color: "transparent"

    Timer {
        id: closeTimer

        interval: popout.closeDelay
        onTriggered: {
            if (!popout.hoveredWidget && !popout.pointerOnPanel && !popout.held && !popout.barHolds)
                popout.close()
        }
    }

    FrameAnimation {
        running: popout.visible
        onTriggered: popout.stepSpring(frameTime)
    }

    NumberAnimation {
        id: enter

        target: popout
        property: "reveal"
        to: 1
        duration: popout.spatialDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.spatialCurve
    }

    NumberAnimation {
        id: exit

        target: popout
        property: "reveal"
        to: 0
        duration: popout.spatialDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.spatialCurve
        onFinished: {
            popout.framesUntilHidden = 2
            popout.update()
        }
    }

    NumberAnimation {
        id: showContents

        target: popout
        property: "contentsShown"
        to: 1
        duration: popout.fadeInDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.fadeInCurve
    }

    NumberAnimation {
        id: hideContents

        target: popout
        property: "contentsShown"
        to: 0
        duration: popout.fadeOutDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.fadeOutCurve
    }

    NumberAnimation {
        id: fadeIn

        target: popout
        property: "incoming"
        to: 1
        duration: popout.fadeInDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.fadeInCurve
    }

    NumberAnimation {
        id: fadeOut

        target: popout
        property: "outgoing"
        to: 0
        duration: popout.fadeOutDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: popout.fadeOutCurve
        onFinished: popout.back.sourceComponent = null
    }

    // NetworkFlyout.qml changes `takesFocus` when its password field is shown.
    // Activate the shared panel at that point, not only when it first opens.
    Connections {
        target: popout.widget
        // Most widgets have no takesFocus
        ignoreUnknownSignals: true

        function onTakesFocusChanged() {
            Qt.callLater(popout.syncInputFocus)
        }
    }

    Connections {
        target: popout.bar.Window.window

        function onVisibleChanged() {
            if (!popout.bar.Window.window?.visible)
                popout.finishHiding()
        }
    }

    // The window's space beside the panel takes clicks too, so a press there closes the panel
    MouseArea {
        anchors.fill: parent
        onPressed: mouse => {
            if (!body.contains(mapToItem(body, mouse.x, mouse.y)))
                popout.close()
        }
    }

    Item {
        anchors.fill: parent
        transform: Matrix4x4 {
            matrix: popout.deform
        }

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            // A soft shadow under the panel, like Caelestia's elevation
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: "#000000"
                shadowOpacity: 0.5
                shadowBlur: 0.8
                blurMax: 24
            }

            ShapePath {
                fillColor: popout.bar.color
                strokeWidth: -1

                PathSvg {
                    path: popout.outline()
                }
            }
        }

        // Where the pointer counts as on the panel. This item holds the body and all its contents, so it keeps the
        // hover whatever is under the pointer, and the panel's shape is checked here instead of by its size
        HoverHandler {
            id: panelHover

            // Off once closed, so it never stays hovered while the panel is hidden
            enabled: popout.visible && popout.framesUntilHidden === 0
            onHoveredChanged: popout.trackPointer(hovered, point.position)
            onPointChanged: popout.trackPointer(hovered, point.position)
        }

        // The panel's body; the contents sit at its outer edge, so they slide out from behind the bar with it
        Item {
            id: body

            x: popout.vertical ? (popout.edge === "left" ? 0 : popout.width - width) : popout.start
            y: popout.vertical ? popout.start : (popout.edge === "top" ? 0 : popout.height - height)
            width: popout.vertical ? popout.shownDepth : popout.length
            height: popout.vertical ? popout.length : popout.shownDepth
            clip: true

            Loader {
                id: loaderA

                anchors.verticalCenter: popout.vertical ? body.verticalCenter : undefined
                anchors.horizontalCenter: popout.vertical ? undefined : body.horizontalCenter
                anchors.right: popout.edge === "left" ? body.right : undefined
                anchors.left: popout.edge === "right" ? body.left : undefined
                anchors.bottom: popout.edge === "top" ? body.bottom : undefined
                anchors.top: popout.edge === "bottom" ? body.top : undefined
                anchors.margins: popout.padding
                opacity: (popout.frontIsA ? popout.incoming : popout.outgoing) * popout.contentsShown
                visible: opacity > 0
            }

            Loader {
                id: loaderB

                anchors.verticalCenter: popout.vertical ? body.verticalCenter : undefined
                anchors.horizontalCenter: popout.vertical ? undefined : body.horizontalCenter
                anchors.right: popout.edge === "left" ? body.right : undefined
                anchors.left: popout.edge === "right" ? body.left : undefined
                anchors.bottom: popout.edge === "top" ? body.bottom : undefined
                anchors.top: popout.edge === "bottom" ? body.top : undefined
                anchors.margins: popout.padding
                opacity: (popout.frontIsA ? popout.outgoing : popout.incoming) * popout.contentsShown
                visible: opacity > 0
            }
        }
    }
}
