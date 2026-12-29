#include "phonedialog.h"

#include "firewall.h"
#include "own.h"
#include "settings.h"

#include <KLocalizedString>
#include <KMessageWidget>
#include <Prison/Barcode>

#include <QAction>
#include <QDBusInterface>
#include <QDBusReply>
#include <QDialogButtonBox>
#include <QEvent>
#include <QJsonArray>
#include <QLabel>
#include <QLocale>
#include <QPainter>
#include <QProgressBar>
#include <QPushButton>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

namespace
{
/// So often the service is asked to go on taking photos: well within the
/// minute after which it stops.
constexpr int Again = 10'000;
constexpr int CodeSize = 280;

QDBusInterface power()
{
    return {u"org.freedesktop.PowerManagement"_s, u"/org/freedesktop/PowerManagement/Inhibit"_s, u"org.freedesktop.PowerManagement.Inhibit"_s};
}
}

PhoneDialog::PhoneDialog(Own *own, QWidget *parent)
    : QDialog(parent)
    , m_own(own)
    , m_firewall(new Firewall(this))
{
    setAttribute(Qt::WA_DeleteOnClose);
    setWindowTitle(i18nc("@title:window", "Photos from a phone"));
    auto *all = new QVBoxLayout(this);
    auto *top = new QHBoxLayout;
    top->setSpacing(24);
    all->addLayout(top);

    m_code = new QLabel;
    m_code->setFixedSize(CodeSize, CodeSize);
    m_code->setAlignment(Qt::AlignCenter);
    m_code->setAccessibleName(i18nc("@info", "Code for the prmp app"));
    top->addWidget(m_code, 0, Qt::AlignTop);
    auto *right = new QVBoxLayout;
    top->addLayout(right, 1);
    const auto paragraph = [](const QString &html) {
        auto *l = new QLabel(html);
        l->setTextFormat(Qt::RichText);
        l->setWordWrap(true);
        return l;
    };
    auto *steps = paragraph(i18nc("@info",
                                  "<ol style=\"margin-left:-20px\"><li><b>Bring both into the same Wi-Fi</b>, the phone and this computer. At home that is the case already.</li>"
                                  "<li><b>Read this code with the phone</b>, with its camera, or in the prmp app under Settings, tab App: “Send to a computer”.</li>"
                                  "<li><b>Choose on the phone</b> from which day on, and press “Send”.</li></ol>"
                                  "<p>The photos go straight into your library, each into the folder of its month. Those that are in it already are left out, and nothing is deleted on the phone.</p>"));
    right->addWidget(steps);
    auto *away = paragraph(i18nc("@info",
                                 "<b>No Wi-Fi, or it does not work?</b> In hotels, devices often cannot reach each other. Then switch on the hotspot of the phone, connect this computer to it, and read the code again. The photos do not go over the mobile network that way."));
    away->setForegroundRole(QPalette::PlaceholderText);
    right->addWidget(away);
    right->addStretch();

    m_trouble = new QLabel;
    m_trouble->setTextFormat(Qt::PlainText);
    m_trouble->setWordWrap(true);
    m_trouble->hide();
    all->addWidget(m_trouble);
    m_wall = new KMessageWidget;
    m_wall->setWordWrap(true);
    m_wall->setTextFormat(Qt::PlainText);
    m_wall->setCloseButtonVisible(false);
    m_wall->hide();
    all->addWidget(m_wall);

    auto *line = new QFrame;
    line->setFrameShape(QFrame::HLine);
    all->addWidget(line);
    m_waiting = new QLabel(i18nc("@info", "Waiting for a phone…"));
    all->addWidget(m_waiting);
    m_phones = new QWidget;
    m_lines = new QVBoxLayout(m_phones);
    m_lines->setContentsMargins(0, 0, 0, 0);
    m_phones->hide();
    all->addWidget(m_phones);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Close);
    m_see = buttons->addButton(i18nc("@action:button", "Show the New Photos"), QDialogButtonBox::ActionRole);
    m_see->setIcon(QIcon::fromTheme(u"document-open-recent"_s));
    m_see->hide();
    connect(m_see, &QPushButton::clicked, this, [this] {
        Q_EMIT newWanted();
        accept();
    });
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    all->addWidget(buttons);

    connect(own, &Own::phonesChanged, this, &PhoneDialog::showPhones);
    m_again.setInterval(Again);
    connect(&m_again, &QTimer::timeout, this, &PhoneDialog::ask);
    m_again.start();
    showFirewall();
    keepAwake();
    ask();
    resize(720, sizeHint().height());
}

PhoneDialog::~PhoneDialog()
{
    if (m_awake != 0) {
        power().asyncCall(u"UnInhibit"_s, m_awake);
    }
    m_own->photos()->remove(u"/library/receive"_s, m_own, [](const Answer &) { });
}

void PhoneDialog::keepAwake()
{
    const auto call = power().asyncCall(u"Inhibit"_s, i18nc("@title", "prmp Photos"), i18nc("@info a reason not to go to sleep", "Photos come from a phone"));
    auto *w = new QDBusPendingCallWatcher(call, this);
    connect(w, &QDBusPendingCallWatcher::finished, this, [this, w] {
        const QDBusPendingReply<uint> reply = *w;
        w->deleteLater();
        if (reply.isValid()) {
            m_awake = reply.value();
        }
    });
}

void PhoneDialog::ask()
{
    m_own->photos()->put(u"/library/receive"_s, {}, this, [this](const Answer &a) {
        heard(a);
    });
}

void PhoneDialog::heard(const Answer &a)
{
    m_trouble->setVisible(!a.ok());
    if (!a.ok()) {
        m_link.clear();
        m_code->clear();
        m_trouble->setText(a.error == u"no_network"_s ? i18nc("@info", "This computer is not in a network. Connect it to the same Wi-Fi as the phone, or to the hotspot of the phone. The code comes by itself then.")
                               : a.error == u"no_library"_s ? i18nc("@info", "The folder of your library is not there. If it is on another disk: is that plugged in?")
                                                            : a.text());
        return;
    }
    if (const auto link = a.json[u"link"].toString(); link != m_link) {
        m_link = link;
        showCode();
    }
    showPhones(a.json[u"phones"].toArray());
}

void PhoneDialog::showCode()
{
    if (m_link.isEmpty()) {
        return;
    }
    auto code = Prison::Barcode::create(Prison::QRCode);
    if (!code) {
        return;
    }
    code->setData(m_link);
    // Black on white in every colour scheme: some cameras read nothing else.
    code->setForegroundColor(Qt::black);
    code->setBackgroundColor(Qt::white);
    const double ratio = devicePixelRatioF();
    const int whole = qRound(CodeSize * ratio);
    // As large as whole pixels for each of its squares allow, with a margin.
    const int squares = std::max(1, qRound(code->preferredSize(1).width()));
    const int side = std::max(1, whole * 9 / 10 / squares) * squares;
    QPixmap picture(whole, whole);
    picture.fill(Qt::white);
    QPainter(&picture).drawImage((whole - side) / 2, (whole - side) / 2, code->toImage({double(side), double(side)}));
    picture.setDevicePixelRatio(ratio);
    m_code->setPixmap(picture);
}

void PhoneDialog::changeEvent(QEvent *e)
{
    QDialog::changeEvent(e);
    if (e->type() == QEvent::DevicePixelRatioChange) {
        showCode();
    }
}

void PhoneDialog::showPhones(const QJsonArray &phones)
{
    m_waiting->setVisible(phones.isEmpty());
    m_phones->setVisible(!phones.isEmpty());
    if (phones.isEmpty()) {
        return;
    }
    if (!Settings::phonesGetIn()) {
        // One came through.
        Settings::setPhonesGetIn();
    }
    m_wall->animatedHide();
    while (m_lines->count() > phones.size()) {
        auto *last = m_lines->takeAt(m_lines->count() - 1);
        delete last->widget();
        delete last;
    }
    bool some = false;
    bool done = true;
    for (int n = 0; n < phones.size(); ++n) {
        if (n >= m_lines->count()) {
            auto *w = new QWidget;
            auto *row = new QHBoxLayout(w);
            row->setContentsMargins(0, 2, 0, 2);
            auto *icon = new QLabel;
            icon->setPixmap(QIcon::fromTheme(u"smartphone"_s).pixmap(22, 22));
            row->addWidget(icon);
            auto *text = new QLabel;
            text->setObjectName("text");
            text->setTextFormat(Qt::PlainText);
            text->setWordWrap(true);
            row->addWidget(text, 2);
            auto *bar = new QProgressBar;
            bar->setObjectName("bar");
            bar->setTextVisible(false);
            row->addWidget(bar, 1);
            m_lines->addWidget(w);
        }
        const auto p = phones[n].toObject();
        auto *w = m_lines->itemAt(n)->widget();
        auto *text = w->findChild<QLabel *>(u"text"_s);
        auto *bar = w->findChild<QProgressBar *>(u"bar"_s);
        const auto name = p[u"name"].toString();
        const auto state = p[u"state"].toString();
        const int photos = p[u"photos"].toInt();
        const int left = p[u"left"].toInt();
        some = some || photos > left;
        done = done && state == u"done";
        if (state == u"comparing") {
            text->setText(i18nc("@info %1: a phone", "%1 compares its photos with your library, or you are choosing there which ones to send.", name));
        } else if (state == u"sending") {
            text->setText(i18nc("@info %1: a phone, %2 of %3 photos", "%1 is sending: %2 of %3 are here", name, photos - left, photos));
        } else if (state == u"gone") {
            text->setText(photos > 0 ? i18ncp("@info %2: a phone", "%2 does not answer any more, and %1 photo is missing. Read the code again on the phone: it goes on where it was.",
                                              "%2 does not answer any more, and %1 photos are missing. Read the code again on the phone: it goes on where it was.",
                                              left,
                                              name)
                                     : i18nc("@info %1: a phone", "%1 does not answer any more. Read the code again on the phone.", name));
        } else {
            text->setText(photos > 0 ? i18ncp("@info %2: a phone", "%2: %1 photo is in your library now.",
                                              "%2: all %1 photos are in your library now.",
                                              photos,
                                              name)
                                     : i18nc("@info %1: a phone", "%1: all of its photos were in your library already.", name));
        }
        bar->setVisible(state == u"sending");
        bar->setRange(0, std::max(photos, 1));
        bar->setValue(photos - left);
    }
    m_see->setVisible(some);
    if (done && some && !std::exchange(m_done, true)) {
        Q_EMIT photosCame();
    }
    m_done = done;
}

void PhoneDialog::showFirewall()
{
    const auto name = m_firewall->name();
    if (name.isEmpty() || Settings::phonesGetIn()) {
        return;
    }
    m_wall->setMessageType(KMessageWidget::Warning);
    m_wall->setText(i18nc("@info %1: ufw or firewalld", "The firewall of this computer (%1) keeps phones out until it is told to let them in. This is needed only once; the password of this computer is asked for.", name));
    auto *a = new QAction(QIcon::fromTheme(u"security-medium"_s), i18nc("@action:button", "Let Phones In"), m_wall);
    connect(a, &QAction::triggered, this, [this, a] {
        a->setEnabled(false);
        m_firewall->letIn([this, a](const QString &why) {
            a->setEnabled(true);
            if (!why.isEmpty()) {
                m_wall->setMessageType(KMessageWidget::Error);
                m_wall->setText(why);
                return;
            }
            Settings::setPhonesGetIn();
            m_wall->removeAction(a);
            m_wall->setMessageType(KMessageWidget::Positive);
            m_wall->setText(i18nc("@info", "The firewall lets phones in now. Read the code with the phone."));
        });
    });
    m_wall->addAction(a);
    m_wall->show();
}
