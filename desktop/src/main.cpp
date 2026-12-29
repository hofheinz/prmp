// prmp photos: the user's photo library, its albums, slideshows here and on
// the TV, and what a prmp player at home has, on a computer with KDE.

#include "cards.h"
#include "own.h"
#include "player.h"
#include "settings.h"
#include "window.h"

#include <KAboutData>
#include <KCrash>
#include <KDBusService>
#include <KIconTheme>
#include <KLocalizedString>
#include <KStyleManager>
#include <KWindowSystem>

#include <QApplication>
#include <QCommandLineParser>
#include <QDir>

using namespace Qt::StringLiterals;

namespace
{
/// What the program was started with, by the user or by the popup for a
/// memory card.
void run(QCommandLineParser &args, Window &window, const QStringList &line, const QString &folder)
{
    args.parse(line);
    QStringList paths;
    const auto wanted = args.positionalArguments();
    for (const auto &w : wanted) {
        const auto u = QUrl::fromUserInput(w, folder, QUrl::AssumeLocalFile);
        if (u.isLocalFile()) {
            paths.append(u.toLocalFile());
        }
    }
    window.copyFrom(paths);
}
}

int main(int argc, char **argv)
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    KStyleManager::initStyle();
    KLocalizedString::setApplicationDomain("prmp-photos");

    KAboutData about(u"prmp-photos"_s,
                     i18nc("@title the name of the program", "prmp Photos"),
                     QStringLiteral(PROJECT_VERSION),
                     i18n("Your photo library, its albums, and slideshows here and on the TV"),
                     KAboutLicense::MIT);
    about.setHomepage(u"https://github.com/hofheinz/prmp"_s);
    about.setBugAddress("https://github.com/hofheinz/prmp/issues");
    about.setOrganizationDomain("hofheinz.github.io");
    about.setDesktopFileName(u"io.github.hofheinz.prmp.photos"_s);
    KAboutData::setApplicationData(about);
    KCrash::initialize();
    QApplication::setWindowIcon(QIcon::fromTheme(u"io.github.hofheinz.prmp.photos"_s));

    QCommandLineParser args;
    about.setupCommandLine(&args);
    args.addPositionalArgument(u"folder"_s, i18nc("@info:shell", "Folder of a memory card, or photos, to copy into the library"), u"[folder…]"_s);
    args.process(app);
    about.processCommandLine(&args);

    // One program for all: a memory card plugged in later comes to it.
    KDBusService service(KDBusService::Unique);
    Settings::migrate();
    Player player;
    Own own(&player);
    Cards cards(nullptr);
    auto *window = new Window(&player, &own, &cards);
    QObject::connect(&service, &KDBusService::activateRequested, window, [&args, window](const QStringList &line, const QString &folder) {
        window->show();
        KWindowSystem::updateStartupId(window->windowHandle());
        KWindowSystem::activateWindow(window->windowHandle());
        if (!line.isEmpty()) {
            run(args, *window, line, folder);
        }
    });
    window->show();
    player.start(Settings::pairing());
    own.start();
    // Once the window is there.
    QMetaObject::invokeMethod(window, [&args, &app, window] {
        run(args, *window, app.arguments(), QDir::currentPath());
    }, Qt::QueuedConnection);
    return app.exec();
}
