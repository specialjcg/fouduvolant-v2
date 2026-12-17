module View.DangerConfirm exposing (dangerAction, dangerModal)

import Html exposing (..)
import Html.Attributes exposing (class, style)
import Html.Events exposing (onClick)
import Types exposing (..)


dangerAction : Danger -> Msg
dangerAction danger =
    case danger of
        DeleteTournamentDanger tournament ->
            DeleteTournament tournament.id


type alias Wording =
    { title : String
    , body : List (Html Msg)
    , confirmLabel : String
    }


describe : Danger -> Wording
describe danger =
    case danger of
        DeleteTournamentDanger tournament ->
            { title = "Supprimer le tournoi ?"
            , body = [ strong [] [ text tournament.name ], text " sera effacé avec ses équipes et tous ses scores." ]
            , confirmLabel = "Supprimer"
            }


dangerModal : Maybe Danger -> Html Msg
dangerModal maybeDanger =
    case maybeDanger of
        Nothing ->
            text ""

        Just danger ->
            let
                wording =
                    describe danger
            in
            div
                [ style "position" "fixed"
                , style "inset" "0"
                , style "background" "rgba(0,0,0,.5)"
                , style "display" "flex"
                , style "align-items" "center"
                , style "justify-content" "center"
                , style "z-index" "1000"
                ]
                [ div [ class "panel", style "max-width" "26rem" ]
                    [ h2 [] [ text wording.title ]
                    , p [] (wording.body ++ [ text " Impossible d'annuler." ])
                    , div [ class "row", style "justify-content" "flex-end" ]
                        [ button [ class "secondary", onClick CancelDanger ] [ text "Annuler" ]
                        , button [ class "danger", onClick ConfirmDanger ] [ text wording.confirmLabel ]
                        ]
                    ]
                ]
