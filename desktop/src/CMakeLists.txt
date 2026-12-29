# All but main(), for the tests, too.
add_library(photos STATIC
    cardfiles.cpp
    cards.cpp
    copyjob.cpp
    copystatus.cpp
    crop.cpp
    dragscroll.cpp
    files.cpp
    firewall.cpp
    importdialog.cpp
    outgoing.cpp
    own.cpp
    pairdialog.cpp
    phonedialog.cpp
    photomodel.cpp
    photopage.cpp
    photoview.cpp
    player.cpp
    settings.cpp
    settingsdialog.cpp
    setupdialog.cpp
    showbar.cpp
    sidebar.cpp
    slideshow.cpp
    thumbs.cpp
    tutorials.cpp
    types.cpp
    window.cpp
    window_library.cpp
    workflow.cpp
)
target_compile_definitions(photos PUBLIC PROJECT_VERSION="${PROJECT_VERSION}")
target_include_directories(photos PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(photos PUBLIC
    Qt6::Concurrent
    Qt6::DBus
    Qt6::Network
    Qt6::WebSockets
    Qt6::Widgets
    KF6::ConfigCore
    KF6::ConfigGui
    KF6::ConfigWidgets
    KF6::CoreAddons
    KF6::FileMetaData
    KF6::GuiAddons
    KF6::I18n
    KF6::JobWidgets
    KF6::KIOFileWidgets
    KF6::KIOGui
    KF6::KIOWidgets
    KF6::Prison
    KF6::Solid
    KF6::WidgetsAddons
    KF6::XmlGui
)

add_executable(prmp-photos main.cpp prmp-photos.qrc)
target_link_libraries(prmp-photos PRIVATE photos KF6::Crash KF6::DBusAddons KF6::IconThemes KF6::WindowSystem)
install(TARGETS prmp-photos ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})
