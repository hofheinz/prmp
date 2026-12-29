# The desktop program for the photo library: docs/DESKTOP.md.

cmake_minimum_required(VERSION 3.22)

# One version for everything: the player's.
file(STRINGS "${CMAKE_CURRENT_SOURCE_DIR}/../player/Cargo.toml" cargo REGEX "^version = \"[0-9.]+\"")
if(cargo)
    string(REGEX REPLACE "^version = \"([0-9.]+)\".*" "\\1" PRMP_VERSION "${cargo}")
endif()
if(NOT PRMP_VERSION)
    message(FATAL_ERROR "No version: this folder is built within the prmp sources")
endif()
project(prmp-photos VERSION ${PRMP_VERSION} LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(QT_MIN_VERSION 6.8)
set(KF_MIN_VERSION 6.10)

find_package(ECM ${KF_MIN_VERSION} REQUIRED NO_MODULE)
list(APPEND CMAKE_MODULE_PATH ${ECM_MODULE_PATH})
include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)
include(ECMInstallIcons)
include(FeatureSummary)

find_package(Qt6 ${QT_MIN_VERSION} REQUIRED COMPONENTS Concurrent DBus Network WebSockets Widgets)
find_package(KF6 ${KF_MIN_VERSION} REQUIRED COMPONENTS
    Config ConfigWidgets CoreAddons Crash DBusAddons FileMetaData GuiAddons I18n IconThemes JobWidgets KIO
    Prison Solid WidgetsAddons WindowSystem XmlGui)

add_definitions(-DTRANSLATION_DOMAIN="prmp-photos")

add_subdirectory(src)
add_subdirectory(data)
ki18n_install(po)
if(BUILD_TESTING)
    find_package(Qt6 ${QT_MIN_VERSION} REQUIRED COMPONENTS Test)
    add_subdirectory(autotests)
endif()

feature_summary(WHAT ALL FATAL_ON_MISSING_REQUIRED_PACKAGES)
