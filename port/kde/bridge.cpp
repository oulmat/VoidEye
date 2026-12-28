// SPDX-License-Identifier: MIT
// One private local renderer, one bounded frame in flight, no input hooks.
#include <QQmlExtensionPlugin>
#include <QQuickItem>
#include <QQuickWindow>
#include <QGuiApplication>
#include <QScreen>
#include <QSGSimpleTextureNode>
#include <QSGTexture>
#include <QImage>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QFile>
#include <QDir>
#include <QTimer>
#include <QPointer>
#include <QtEndian>
#include <unistd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <memory>
#include <cmath>
#include <algorithm>

class FrameItem : public QQuickItem {
    Q_OBJECT
    QLocalServer server;
    QPointer<QLocalSocket> peer;
    QTimer discover, request, watchdog;
    std::unique_ptr<QLockFile> election;
    QImage frame;
    QPointF hover{-1,-1}, click{-1,-1};
    int clickPhase=0;
    bool waiting=false, fullscreenHere=false;
    static constexpr int MaxBytes=4*360000;

    bool target() const {
        auto w=window();
        if(!isVisible() || !w || !w->isVisible() || !w->screen() || w->screen()!=QGuiApplication::primaryScreen()) return false;
        // Don't let a tiny wallpaper chooser thumbnail monopolize the real desktop renderer.
        const auto g=w->screen()->geometry().size();
        return std::abs(width()-g.width())<=4 && std::abs(height()-g.height())<=4;
    }
    void closePeer() {
        request.stop(); watchdog.stop(); waiting=false;
        if(peer) { auto p=peer.data();peer=nullptr;p->disconnect(this);p->abort();p->deleteLater(); }
        clickPhase=0;hover={-1,-1};frame={};update();
    }
    void stop() {closePeer(); if(server.isListening())server.close();election.reset();}
    void bind() {
        if(!target()){if(server.isListening())stop();return;}
        if(server.isListening())return;
        const QByteArray runtime=qgetenv("XDG_RUNTIME_DIR");
        struct stat st{};
        if(!runtime.startsWith('/') || lstat(runtime.constData(),&st) || !S_ISDIR(st.st_mode) ||
           st.st_uid!=getuid() || (st.st_mode&077)!=0) return;
        const auto name=QString::fromLocal8Bit(runtime)+"/voideye-plasma-v1.sock";
        auto lock=std::make_unique<QLockFile>(name+".lock");
        if(!lock->tryLock(0))return;
        // A crash can leave a stale UNIX socket. Never remove a regular file, symlink, other
        // owner's entry, or a socket owned by another instance of this plugin (election above).
        const auto path=QFile::encodeName(name);
        if(lstat(path.constData(),&st)==0){
            if(!S_ISSOCK(st.st_mode)||st.st_uid!=getuid())return;
            if(!QLocalServer::removeServer(name))return;
        }
        server.setSocketOptions(QLocalServer::UserAccessOption);
        server.setMaxPendingConnections(1);
        if(server.listen(name))election=std::move(lock);
    }
    void accept() {
        while(server.hasPendingConnections()){
            auto p=server.nextPendingConnection();
            if(!p)break;
            struct ucred cred{};socklen_t n=sizeof cred;
            if(peer || getsockopt(p->socketDescriptor(),SOL_SOCKET,SO_PEERCRED,&cred,&n) || n!=sizeof cred || cred.uid!=getuid()){
                p->abort();p->deleteLater();continue;
            }
            peer=p;p->setReadBufferSize(MaxBytes+17);
            connect(p,&QLocalSocket::readyRead,this,[this]{read();});
            connect(p,&QLocalSocket::disconnected,this,[this]{closePeer();});
            request.start(0);
        }
    }
    void ask() {
        if(!peer || waiting)return;
        if(!target() || !window()->isExposed()){request.start(400);return;}
        const int w=std::clamp(int(width()),1,16384), h=std::clamp(int(height()),1,16384);
        char b[16]={'V','E','Q','1'};qToLittleEndian<quint16>(w,b+4);qToLittleEndian<quint16>(h,b+6);
        QPointF p=clickPhase?click:hover;
        bool inside=!fullscreenHere && std::isfinite(p.x())&&std::isfinite(p.y())&&p.x()>=0&&p.y()>=0&&p.x()<w&&p.y()<h;
        qToLittleEndian<qint16>(inside?int(p.x()):-1,b+8);qToLittleEndian<qint16>(inside?int(p.y()):-1,b+10);
        b[12]=((clickPhase==2 && inside)?1:0) | (fullscreenHere?2:0);if(clickPhase)--clickPhase;
        waiting=true;
        if(peer->write(b,sizeof b)!=sizeof b){closePeer();return;}
        // The first Vulkan frame may compile cold on a software adapter.
        // Once any frame was accepted, an unresponsive peer gets the usual short timeout.
        watchdog.start(frame.isNull() ? 65000 : 20000);
    }
    void read() {
        if(!peer)return;
        if(!waiting){closePeer();return;}
        if(peer->bytesAvailable()<16)return;
        const auto h=peer->peek(16);
        const auto *p=h.constData();
        auto w=qFromLittleEndian<quint16>(p+4),height=qFromLittleEndian<quint16>(p+6);
        auto len=qFromLittleEndian<quint32>(p+8);
        auto delay=qFromLittleEndian<quint16>(p+12),state=qFromLittleEndian<quint16>(p+14);
        if(h.left(4)!="VER1" || delay<40 || delay>1000 ||
          (!state && (!w || !height || w>768 || height>768 || quint32(w)*height>360000 || len!=quint32(w)*height*4)) ||
          (state==1 && (w||height||len)) || state>1 || len>MaxBytes || peer->bytesAvailable()>qint64(16+len)){
            closePeer();return;
        }
        if(peer->bytesAvailable()<qint64(16+len))return;
        peer->read(16);const auto bytes=peer->read(len);
        if(!state){
            if(bytes.size()!=len){closePeer();return;}
            frame=QImage(reinterpret_cast<const uchar*>(bytes.constData()),w,height,int(w)*4,QImage::Format_RGBA8888).copy();
            update();
        }
        watchdog.stop();waiting=false;request.start(delay);
    }
protected:
    void componentComplete() override{
        QQuickItem::componentComplete();discover.start(1000);QTimer::singleShot(0,this,[this]{bind();});
    }
    QSGNode *updatePaintNode(QSGNode *old,UpdatePaintNodeData*) override{
        delete old; // also deletes previous owned texture on scene-graph thread
        if(!window() || frame.isNull())return nullptr;
        auto t=window()->createTextureFromImage(frame);
        if(!t)return nullptr;
        auto node=new QSGSimpleTextureNode;
        node->setTexture(t);node->setOwnsTexture(true);
        node->setFiltering(QSGTexture::Linear);node->setRect(boundingRect());return node;
    }
    void geometryChange(const QRectF &a,const QRectF &b) override{QQuickItem::geometryChange(a,b);update();}
public:
    FrameItem(){
        setFlag(ItemHasContents,true);setAcceptedMouseButtons(Qt::NoButton);
        request.setSingleShot(true);watchdog.setSingleShot(true);
        connect(&server,&QLocalServer::newConnection,this,[this]{accept();});
        connect(&discover,&QTimer::timeout,this,[this]{bind();});
        connect(&request,&QTimer::timeout,this,[this]{ask();});
        connect(&watchdog,&QTimer::timeout,this,[this]{closePeer();});
    }
    ~FrameItem() override{stop();}
    Q_INVOKABLE void foreground(bool fullscreen, const QRectF &taskScreen) {
        auto w=window();
        fullscreenHere=fullscreen && w && w->screen() && (taskScreen.isEmpty() || taskScreen.intersects(w->screen()->geometry()));
        if(fullscreenHere){clickPhase=0;hover={-1,-1};}
    }
    Q_INVOKABLE void clearPointer(){hover={-1,-1};}
    Q_INVOKABLE void localPoint(const QPointF &p){hover=p;}
    Q_INVOKABLE void localTap(const QPointF &p){if(peer){click=p;clickPhase=2;}}
};
class BridgePlugin final: public QQmlExtensionPlugin {
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QQmlExtensionInterface_iid)
public:
    void registerTypes(const char*uri) override{qmlRegisterType<FrameItem>(uri,1,0,"FrameItem");}
};
#include "bridge.moc"
