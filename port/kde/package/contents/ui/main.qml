import QtQuick
import org.kde.plasma.plasmoid
import org.kde.taskmanager as Tasks
import "bridge" as Bridge

WallpaperItem {
    id: wallpaper
    // Plasma already exposes its own task model to shell components. Only read the
    // foreground fullscreen flag/output; never inspect window titles or global input.
    Tasks.TasksModel {
        id: tasks
        groupMode: Tasks.TasksModel.GroupDisabled
        function syncFullscreen() {
            const i = activeTask
            const full = i.valid && !!data(i, Tasks.AbstractTasksModel.IsFullScreen)
            const geometry = full ? data(i, Tasks.AbstractTasksModel.ScreenGeometry) : Qt.rect(0,0,0,0)
            eye.foreground(full, geometry || Qt.rect(0,0,0,0))
        }
        onActiveTaskChanged: syncFullscreen()
        onDataChanged: syncFullscreen()
        onModelReset: syncFullscreen()
        Component.onCompleted: syncFullscreen()
    }
    // No focus, keyboard handlers or pointer grabs. Plasma keeps ownership of desktop interaction.
    Rectangle { anchors.fill: parent; color: "#0a1013" }
    Bridge.FrameItem {
        id: eye
        anchors.fill: parent
        HoverHandler {
            id: hover
            blocking: false
            onHoveredChanged: if (!hovered) eye.clearPointer()
            onPointChanged: if (hovered) eye.localPoint(point.position)
        }
        TapHandler {
            acceptedButtons: Qt.LeftButton
            gesturePolicy: TapHandler.DragThreshold
            grabPermissions: PointerHandler.ApprovesTakeOverByAnything
            onTapped: (eventPoint, button) => eye.localTap(eventPoint.position)
        }
    }
}
