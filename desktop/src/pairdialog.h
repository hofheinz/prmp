// Pairing this computer with the player.

#pragma once

#include "settings.h"

#include <QDialog>

class KMessageWidget;
class QLineEdit;
class QPushButton;
class QSpinBox;
class Stranger;

/// What a pairing link says: `prmp://pair?h=HOST&p=PORT&fp=SHA256&c=CODE`.
struct PairingLink {
    QString host;
    int port = 7443;
    QString fingerprint;
    QString code;

    /// None: it is no such link.
    static std::optional<PairingLink> of(const QString &text);
};

/// The start of a fingerprint, as `prmpctl pair` shows it.
QString shortFingerprint(const QString &fingerprint);

class PairDialog : public QDialog
{
    Q_OBJECT

public:
    explicit PairDialog(QWidget *parent);

private:
    void changed();
    void look();
    void pair(const QString &fingerprint);
    void failed(const QString &why);

    KMessageWidget *m_message;
    QLineEdit *m_address;
    QSpinBox *m_port;
    QLineEdit *m_code;
    QLineEdit *m_name;
    QPushButton *m_go;
    /// From the link: no need to compare it.
    QString m_fingerprint;
    Stranger *m_stranger = nullptr;
};
