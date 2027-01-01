//! Windows RFCOMM server. Advertise the same service UUID the Android client uses.
use std::{
    io,
    net::TcpStream,
    os::windows::io::{AsRawSocket, FromRawSocket, OwnedSocket},
    ptr,
};
use windows_sys::{
    Win32::{Devices::Bluetooth::*, Networking::WinSock::*},
    core::GUID,
};

pub struct Listener {
    socket: OwnedSocket,
    address: SOCKADDR_BTH,
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { WSAGetLastError() })
}

fn check(result: i32) -> io::Result<()> {
    if result == SOCKET_ERROR {
        Err(last_error())
    } else {
        Ok(())
    }
}

impl Listener {
    // The TCP bind performed first by the server also initializes Winsock.
    pub fn bind() -> io::Result<Self> {
        unsafe {
            let raw = socket(AF_BTH.into(), SOCK_STREAM, BTHPROTO_RFCOMM as i32);
            if raw == INVALID_SOCKET {
                return Err(last_error());
            }
            let socket = OwnedSocket::from_raw_socket(raw as _);
            let mut address = SOCKADDR_BTH {
                addressFamily: AF_BTH,
                port: u32::MAX, // BT_PORT_ANY
                ..Default::default()
            };
            let enabled = 1u32;
            for option in [SO_BTH_AUTHENTICATE, SO_BTH_ENCRYPT] {
                check(setsockopt(
                    raw,
                    SOL_RFCOMM as i32,
                    option as i32,
                    ptr::from_ref(&enabled).cast(),
                    4,
                ))?;
            }
            let mut size = size_of::<SOCKADDR_BTH>() as i32;
            check(bind(raw, ptr::from_ref(&address).cast(), size))?;
            check(getsockname(
                raw,
                ptr::from_mut(&mut address).cast(),
                &mut size,
            ))?;
            check(listen(raw, 2))?;
            check(ioctlsocket(raw, FIONBIO, &mut 1))?;
            publish(&mut address, RNRSERVICE_REGISTER)?;
            Ok(Self { socket, address })
        }
    }

    pub fn accept(&self) -> io::Result<TcpStream> {
        // Use the generic Winsock stream operations only. TcpListener::accept
        // would attempt to convert a Bluetooth address into an IP address.
        unsafe {
            let raw = accept(
                self.socket.as_raw_socket() as _,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            if raw == INVALID_SOCKET {
                return Err(last_error());
            }
            Ok(TcpStream::from_raw_socket(raw as _))
        }
    }
}

fn publish(address: &mut SOCKADDR_BTH, operation: WSAESETSERVICEOP) -> io::Result<()> {
    let mut name = "Ovelair\0".encode_utf16().collect::<Vec<_>>();
    let mut id = GUID::from_u128(0x873d481a_ad14_4aeb_93de_1a834ecfe777);
    let mut info = CSADDR_INFO {
        LocalAddr: SOCKET_ADDRESS {
            lpSockaddr: ptr::from_mut(address).cast(),
            iSockaddrLength: size_of::<SOCKADDR_BTH>() as i32,
        },
        iSocketType: SOCK_STREAM,
        iProtocol: BTHPROTO_RFCOMM as i32,
        ..Default::default()
    };
    let service = WSAQUERYSETW {
        dwSize: size_of::<WSAQUERYSETW>() as u32,
        lpszServiceInstanceName: name.as_mut_ptr(),
        lpServiceClassId: &mut id,
        dwNameSpace: NS_BTH,
        dwNumberOfCsAddrs: 1,
        lpcsaBuffer: &mut info,
        ..Default::default()
    };
    unsafe { check(WSASetServiceW(&service, operation, 0)) }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = publish(&mut self.address, RNRSERVICE_DELETE);
    }
}
